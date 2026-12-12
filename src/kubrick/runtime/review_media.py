"""Bound and verify current and prior media before including it in a portable review."""
import re
import shutil
from fractions import Fraction
from pathlib import Path
from tempfile import TemporaryDirectory

from kubrick.runtime.filmmaker_board_carrier import validate_board
from kubrick.runtime.runtime_identity import file_digest

BOARD_TYPES = {".avif", ".gif", ".jpeg", ".jpg", ".png", ".webp"}
MEDIA_TYPES = {".mov", ".mp4", ".m4v", ".webm", ".ogv", ".ogg", ".mkv", ".avi", ".ts"}


class StaleAsset(ValueError):
    """The file does not match the recorded content digest."""


def _asset(root, relative):
    if not isinstance(relative, str) or not relative:
        raise ValueError("empty asset path")
    path = (root / relative).resolve()
    if not path.is_relative_to(root.resolve()):
        raise ValueError(f"asset path escapes project: {relative}")
    if not path.is_file():
        raise FileNotFoundError(f"asset unavailable under project: {relative}")
    return path


def _asset_header_matches(header, suffix):
    prefixes = {
        ".jpg": (b"\xff\xd8\xff",),
        ".jpeg": (b"\xff\xd8\xff",),
        ".png": (b"\x89PNG\r\n\x1a\n",),
        ".gif": (b"GIF87a", b"GIF89a"),
        ".mkv": (b"\x1aE\xdf\xa3",),
        ".webm": (b"\x1aE\xdf\xa3",),
        ".ogg": (b"OggS",),
        ".ogv": (b"OggS",),
    }
    if suffix in prefixes:
        return header.startswith(prefixes[suffix])
    if suffix in {".webp", ".avi"}:
        container = b"WEBP" if suffix == ".webp" else b"AVI "
        return header.startswith(b"RIFF") and header[8:12] == container
    if suffix == ".ts":
        return header[:1] == b"G" and header[188:189] == b"G"
    if suffix == ".avif":
        return header[4:8] == b"ftyp" and header[8:12] in {b"avif", b"avis", b"mif1"}
    return header[4:8] in {b"ftyp", b"moov", b"mdat", b"wide", b"free"}


def _copy(root, relative, dest, expected_digest, extensions):
    path = _asset(root, relative)
    suffix = path.suffix.lower()
    if suffix not in extensions:
        raise ValueError(f"unsupported file extension: {suffix}")
    if not isinstance(expected_digest, str) or not re.fullmatch(r"[0-9a-f]{64}", expected_digest):
        raise ValueError("supply the SHA-256 digest of the observed file")
    name = expected_digest + suffix
    media = dest / "media"
    media.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=media) as temp:
        staged = Path(temp) / "asset"
        shutil.copyfile(path, staged)
        with staged.open("rb") as stream:
            header = stream.read(192)
        if file_digest(staged) != expected_digest:
            raise StaleAsset("SHA-256 digest is stale. Recheck the file and record its digest.")
        if not _asset_header_matches(header, suffix):
            raise ValueError(
                "The file header does not match its extension. Supply a readable file."
            )
        board_file_check = (
            validate_board(staged, suffix, expected_digest) if suffix in BOARD_TYPES else None
        )
        staged.replace(media / name)
    return "media/" + name, board_file_check


def _prior_asset(old, previous_path, bundle, field, types):
    path = old.get(field)
    if not path:
        return {"status": "missing"}
    if not isinstance(path, str) or not re.fullmatch(r"media/[0-9a-f]{64}\.[a-z0-9]+", path):
        return {"status": "unverified"}
    try:
        prior, check = _copy(previous_path.parent, path, bundle, Path(path).stem, types)
    except (OSError, ValueError):
        return {"status": "unverified"}
    return {"status": "available", f"prior_{field}": prior, "file_check": check}


def _time_fields(issue):
    return {k: issue.get(k) for k in ("hold_id", "t_start", "t_end", "failed_samples")}


def export_otio(rows, path):
    import opentimelineio as otio

    timeline = otio.schema.Timeline(name="Kubrick review")
    track = otio.schema.Track(name="Picture", kind=otio.schema.TrackKind.Video)
    timeline.tracks.append(track)
    for row in rows:
        rate = Fraction(row["rate"])

        def time(frames):
            return otio.opentime.RationalTime(float(frames), float(rate))

        duration, trim = row["duration_frames"], row["trim"]
        if (
            rate <= 0
            or type(duration) is not int
            or duration < 1
            or type(trim) is not int
            or trim < 0
        ):
            raise ValueError(f"{row['shot_id']}: editorial timing is missing or invalid")
        ref = (
            otio.schema.ExternalReference(target_url=row["media"])
            if row.get("media")
            else otio.schema.MissingReference()
        )
        clip = otio.schema.Clip(
            name=row["shot_id"],
            media_reference=ref,
            source_range=otio.opentime.TimeRange(time(trim), time(duration)),
        )
        clip.metadata["kubrick"] = {
            "shot_id": row["shot_id"],
            "rational_rate": str(rate),
            "decision": row["decision"],
            "untimed": [],
        }
        for issue in row["issues"]:
            start, end = issue["t_start"], issue["t_end"]
            if start is None or end is None:
                clip.metadata["kubrick"]["untimed"].append(issue["defect_code"])
                continue
            first, last = Fraction(str(start)) * rate, Fraction(str(end)) * rate
            if first >= trim + duration or last < trim:
                continue
            first, last = max(first, Fraction(trim)), min(last, Fraction(trim + duration))
            clip.markers.append(
                otio.schema.Marker(
                    name=issue["defect_code"],
                    marked_range=otio.opentime.TimeRange(time(first), time(last - first)),
                    metadata={"kubrick": _time_fields(issue)},
                )
            )
        track.append(clip)
    otio.adapters.write_to_file(timeline, str(path))
