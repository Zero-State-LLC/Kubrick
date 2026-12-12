"""Build a portable, proposal-only review from a compile receipt and shot observations."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
from fractions import Fraction
from pathlib import Path
from tempfile import TemporaryDirectory

from kubrick.plan.shot_intent import fingerprint
from kubrick.qc.edit_route import route
from kubrick.qc.take_qc import ffmpeg_opted_in, score_full
from kubrick.runtime.filmmaker_board_carrier import validate_board
from kubrick.runtime.filmmaker_review_html import render_review
from kubrick.runtime.io_safety import load_structured, resolve_bounded_path
from kubrick.runtime.provenance import utc_timestamp

MODES = {"fixture", "local measurement", "model observation", "human review"}
DECISIONS = {"proceed", "repair", "review"}
BOARD_TYPES = {".avif", ".gif", ".jpeg", ".jpg", ".png", ".webp"}
MEDIA_TYPES = {".mov", ".mp4", ".m4v", ".webm", ".ogv", ".ogg", ".mkv", ".avi", ".ts"}
SPEND = "not_evaluated"
REVIEW_VERSION = "filmmaker-review/2"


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
        digest = hashlib.sha256()
        with staged.open("rb") as stream:
            header = stream.read(256)
            digest.update(header)
            for block in iter(lambda: stream.read(1 << 20), b""):
                digest.update(block)
        if digest.hexdigest() != expected_digest:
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


def _time_fields(issue):
    return {k: issue.get(k) for k in ("hold_id", "t_start", "t_end", "failed_samples")}


def _board_status(shot, board, image, mode, root):
    board = {**board, "carrier": "unverified"}
    board.pop("file_check", None)  # Only the local carrier check can supply this field.
    if board.get("plan") and board.get("gate"):
        from kubrick.gates.board_receipt import matches

        try:
            plan_path = _asset(root, board["plan"])
            plan = load_structured(plan_path)
            gate = load_structured(_asset(root, board["gate"]))
            if not isinstance(gate, dict):
                raise ValueError("Expected a board gate object.")
            selected = [
                f
                for f in plan["frames"]
                if shot["shot_id"] in {f.get("shot_id"), f.get("frame_id")}
            ]
        except (ValueError, OSError, KeyError, TypeError, AttributeError) as exc:
            reason = f"Restore the board plan and gate receipt. {exc}"
            return dict(board, status="review", reason=reason)
        if gate.get("opt_out") is True:
            reason = gate.get("message") or "Board check opted out. Review the locked facts."
            return dict(board, status="review", carrier="opt_out", reason=reason)
        elif len(selected) == 1:
            frame = dict(selected[0])
            label = frame.get("shot_id") or frame.get("frame_id")
            receipts = gate.get("receipts")
            raw_receipt = receipts.get(label) if isinstance(receipts, dict) else None
            if not isinstance(raw_receipt, dict):
                reason = "Generate a board gate receipt for this shot."
                return dict(board, status="review", reason=reason)
            receipt = dict(raw_receipt, base_dir=str(plan_path.parent))
            frame["board_receipt"] = receipt
            locks, inputs = board.get("lock_ids"), receipt.get("inputs")
            if (
                isinstance(locks, list)
                and locks
                and isinstance(inputs, dict)
                and image
                and Path(image).stem == inputs.get("board_sha256")
                and all(matches(plan, frame, lock) for lock in locks)
            ):
                board.update(status="pass", carrier="verified")
            else:
                reason = "Rerun the pixel check for this board and its locks."
                board.update(status="review", reason=reason)
        else:
            board.update(status="review", reason="Board receipt has no matching shot.")
    elif board.get("plan") or board.get("gate") or mode == "local measurement":
        reason = "Supply the board plan and matching pixel-check receipt."
        board.update(status="review", reason=reason)
    elif board.get("status") == "pass":
        if mode == "fixture":
            board["carrier"] = "fixture"
        elif image:
            board["carrier"] = "observation"
        else:
            board.update(status="review", reason="The board image needs verification.")
    return board


def _row(shot, obs, root, dest):
    mode = obs.get("mode")
    current = obs.get("evidence_key") == shot["evidence_key"]
    gaps, issues, assets = [], [], {}
    board_file_check = None

    def gap(field, status, action):
        gaps.append({"field": field, "status": status, "action": action})

    if not current:
        status = "stale" if obs.get("evidence_key") else "missing"
        gap("evidence_key", status, "Observe this shot against its current compiled evidence key.")
    if mode not in MODES or not obs.get("source") or not obs.get("check_version"):
        gap("provenance", "missing", "Record the observation mode, source and check version.")
    observations = obs.get("observed", {})
    if not shot["visible_locks"]:
        gap("visible_locks", "missing", "Declare the shot's locked visual facts in the plan.")
    for expected in shot["visible_locks"]:
        fact = observations.get(expected)
        log = fact if isinstance(fact, dict) else {}
        confirmed = log.get("status") == "observed" and log.get("detail")
        if not confirmed and fact is not True:
            status = "ambiguous" if log.get("status") == "ambiguous" else "unverified"
            detail = f" {log['detail']}" if log.get("detail") else ""
            gap("visible_locks", status, f"Verify lock {expected}.{detail}")

    take = obs.get("take")
    take_mode = obs.get("take_mode")
    opted_in = isinstance(take, dict) and ffmpeg_opted_in(take)
    board_obs = obs.get("board", {})
    for field, required, extensions, label in (
        (
            "image",
            mode != "fixture" or board_obs.get("plan") or board_obs.get("gate"),
            BOARD_TYPES,
            "board image",
        ),
        (
            "media",
            opted_in or (take_mode in MODES and take_mode != "fixture"),
            MEDIA_TYPES,
            "take media",
        ),
    ):
        filename, digest = obs.get(field), obs.get(f"{field}_sha256")
        if filename:
            try:
                assets[field], file_check = _copy(root, filename, dest, digest, extensions)
                if field == "image":
                    board_file_check = file_check
            except StaleAsset as exc:
                gap(field, "stale", f"Recheck the {label} ({filename}). {exc}")
            except FileNotFoundError:
                gap(field, "missing", f"Restore the {label} ({filename}) in the project.")
            except (OSError, ValueError) as exc:
                gap(field, "unverified", f"Verify {label} ({filename}). {exc}")
        elif required or digest:
            gap(field, "missing", f"Supply the {label} and its SHA-256 digest.")

    board = _board_status(shot, board_obs, assets.get("image"), mode, root)
    if board_file_check:
        board["file_check"] = board_file_check
    if board.get("status") != "pass":
        status = "opt_out" if board["carrier"] == "opt_out" else "unverified"
        gap("board", status, board.get("reason") or "Review the board against the locked facts.")
    if isinstance(take, dict) and current:
        if take_mode not in MODES and (take_mode is not None or mode != "fixture"):
            gap("take_mode", "unverified", "Specify the take's evidence mode.")
        if take_mode == "local measurement" and not opted_in:
            gap(
                "take_mode",
                "unverified",
                "Opt in to local FFmpeg checks to measure the supplied take.",
            )
        runner = None
        if opted_in and assets.get("media"):
            from kubrick.qc.local_media import LocalRunner

            runner = LocalRunner(
                root, obs["media"], dest / "frames", take.get("hold_boundaries", [])
            )
        report = score_full(take, runner=runner)
        if runner and runner.observation:
            measured = runner.observation["config"]["source_sha256"]
            if measured == Path(assets["media"]).stem:
                board = dict(board, take_measurement=runner.observation)
            else:
                gap("media", "stale", "The take changed during measurement. Rerun the review.")
                report = score_full(take)
        if not report.get("checks") and not report.get("defects"):
            gap("take", "unverified", "Supply take samples that compute at least one check.")
        if report["status"] == "NOT_COMPUTABLE":
            detail = str(report.get("message") or "take measurements incomplete")
            gap("take", "unverified", f"Resolve the incomplete take checks. {detail}")
        defects = report["defects"]
        assert isinstance(defects, list)
        for defect in defects:
            decision = route({"defects": [dict(defect, shot=shot["shot_id"])]})
            choices = decision["routes"]
            assert isinstance(choices, list)
            issues.append(
                {
                    **defect,
                    "repair": choices[0]["instruction"]
                    if choices
                    else "Review the failed hold and classify its cause.",
                }
            )
    elif not isinstance(take, dict):
        gap("take", "missing", "Supply the take observation and its timing.")
    missing = [g["action"] for g in gaps]
    row = {
        "shot_id": shot["shot_id"],
        "expected": shot,
        "observed": observations,
        "mode": mode or "unverified",
        "source": obs.get("source"),
        "crop": obs.get("crop"),
        "check_version": obs.get("check_version"),
        "observed_at": obs.get("observed_at"),
        "board": board,
        "take_mode": take_mode,
        "issues": issues,
        "missing": missing,
        "evidence_gaps": gaps,
        "decision": "review" if missing else "repair" if issues else "proceed",
        "reason": missing or [i["repair"] for i in issues] or ["All supplied shot checks passed."],
        "rate": str(Fraction(str(obs.get("rate", 24)))),
        "trim": obs.get("trim", 0),
        "duration_frames": obs.get("duration_frames"),
        "authority": "PROPOSED",
        "spend_authority": SPEND,
        **assets,
    }
    row["repair_state"] = ("held" if gaps else "proposed") if issues else None
    row["review_revision"] = fingerprint([REVIEW_VERSION, obs, row])
    return row


def _decision_binding(row):
    return {
        "evidence_key": row["expected"]["evidence_key"],
        "image_sha256": Path(row["image"]).stem if row.get("image") else None,
        "media_sha256": Path(row["media"]).stem if row.get("media") else None,
        "review_revision": row["review_revision"],
    }


def _editor_history(rows, bundle, previous_path, decisions):
    by_id = {r["shot_id"]: r for r in rows}
    previous = load_structured(previous_path) if previous_path else {}
    for old in previous.get("shots", []):
        row = by_id.get(old["shot_id"])
        if row is None:
            continue
        row["board_comparison"] = {"status": "missing"}
        image = old.get("image")
        if image:
            # Prior bundles expose content-addressed local paths only.
            if not isinstance(image, str) or not re.fullmatch(
                r"media/[0-9a-f]{64}\.[a-z0-9]+", image
            ):
                row["board_comparison"]["status"] = "unverified"
                continue
            try:
                prior, file_check = _copy(
                    previous_path.parent, image, bundle, Path(image).stem, BOARD_TYPES
                )
            except (OSError, ValueError):
                row["board_comparison"]["status"] = "unverified"
            else:
                row["board_comparison"] = {
                    "status": "available", "prior_image": prior, "file_check": file_check,
                }

    history = [dict(entry) for entry in previous.get("editor_decisions", [])]
    for shot_id, action, note in decisions:
        if shot_id not in by_id or action not in DECISIONS or not note.strip():
            raise ValueError("editor decision requires a known shot, action and note")
        history.append(
            {
                "shot_id": shot_id,
                "decision": action,
                "note": note.strip(),
                "recorded_at": utc_timestamp(),
                "binding": _decision_binding(by_id[shot_id]),
            }
        )
    for entry in history:
        row = by_id.get(entry["shot_id"])
        current = row is not None and entry.get("binding") == _decision_binding(row)
        entry.update(status="current" if current else "stale", authority="PROPOSED")
        if row is not None:
            row.setdefault("editor_decisions", []).append(entry)
    return history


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
            if first > trim + duration or last < trim:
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


def build(receipt_path, observation_path, out, otio=False, *, previous_review=None, decisions=()):
    receipt = load_structured(receipt_path)
    if receipt.get("status") != "COMPILED":
        raise ValueError("a successful compile receipt is required")
    shot_review = load_structured(_asset(receipt_path.parent, receipt["artifacts"]["shot_review"]))
    if fingerprint(shot_review) != receipt.get("shot_review_digest"):
        raise ValueError("shot review digest does not match compile receipt; recompile the scene")
    if shot_review.get("errors"):
        raise ValueError("shot intent checks failed")
    evidence = load_structured(observation_path)
    shots = shot_review["shots"]
    ids = {s["shot_id"] for s in shots}
    if set(evidence["shots"]) - ids:
        raise ValueError("observation references an unknown shot")
    out = resolve_bounded_path(out, for_write=True)
    out.parent.mkdir(parents=True, exist_ok=True)
    if out.exists():
        raise ValueError("choose a new bundle directory")
    with TemporaryDirectory(dir=out.parent) as temp:
        bundle = Path(temp) / "bundle"
        bundle.mkdir()
        rows = [
            _row(s, evidence["shots"].get(s["shot_id"], {}), observation_path.parent, bundle)
            for s in shots
        ]
        history = _editor_history(rows, bundle, previous_review, decisions)
        report = {
            "version": REVIEW_VERSION,
            "authority": "PROPOSED",
            "spend_authority": SPEND,
            "source_graph_id": shot_review["graph_id"],
            "compile_digest": receipt["normalized_input_digest"],
            "shots": rows,
            "observation_digest": fingerprint(evidence),
            "editor_decisions": history,
        }
        (bundle / "review.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        (bundle / "index.html").write_text(render_review(rows), encoding="utf-8")
        if otio:
            export_otio(rows, bundle / "picture.otio")
        os.rename(bundle, out)
    return report


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--receipt", required=True, type=Path)
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--otio", action="store_true")
    parser.add_argument(
        "--previous-review", type=Path, help="review.json from an earlier local bundle"
    )
    parser.add_argument(
        "--decision",
        nargs=3,
        action="append",
        default=[],
        metavar=("SHOT", "ACTION", "NOTE"),
        help="append an editor proposal with action proceed, repair or review",
    )
    parser.add_argument("--resume", action="store_true", help="verify a local stage before reuse")
    parser.add_argument("--root", type=Path, help="self-contained input tree for --resume")
    args = parser.parse_args(argv)

    def produce(out):
        build(
            args.receipt,
            args.input,
            out,
            args.otio,
            previous_review=args.previous_review,
            decisions=args.decision,
        )
    try:
        if args.resume:
            from kubrick.runtime.checkpoint import checkpoint

            if not args.root:
                parser.error("--resume requires a dedicated --root input directory")
            checkpoint("review", args.root, args.out,
                       {"receipt": args.receipt, "input": args.input,
                        "previous_review": args.previous_review},
                       {"otio": args.otio, "decisions": args.decision}, produce)
        else:
            produce(args.out)
    except (ImportError, KeyError, ValueError, OSError) as exc:
        parser.exit(1, f"review: {exc}\n")
    print(args.out / "index.html")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
