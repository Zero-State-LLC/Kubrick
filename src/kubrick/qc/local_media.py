"""Optional local presentation-clock sampling. No detector or model imports."""

from __future__ import annotations

import argparse
import bisect
import hashlib
import json
import math
import re
import subprocess
from fractions import Fraction
from pathlib import Path
from tempfile import TemporaryDirectory

from kubrick.qc.board_pixels import file_sha256
from kubrick.qc.hold_vision import Frame
from kubrick.qc.vision_observe import sample_times
from kubrick.runtime.io_safety import resolve_bounded_path

VERSION = "local-frames/1"
# Containers with self-contained video. Exclude playlists and external references.
INPUT_OPTIONS = ["-protocol_whitelist", "file", "-format_whitelist", "mov,matroska,webm,avi,mpegts"]


def _call(args):
    result = subprocess.run(args, capture_output=True, timeout=45, check=False)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors="replace")[-800:] or "media command failed")
    return result.stdout


def sample(root: Path, source: Path, cache: Path, cuts=(), holds=()):
    root = root.resolve()
    path = (root / source).resolve()
    if not path.is_relative_to(root) or not path.is_file() or path.stat().st_size > 512 << 20:
        raise ValueError("media must be a local project file under 512 MiB")
    decoder = _call(["ffmpeg", "-version"]).splitlines()[0].decode()
    probe = _call(["ffprobe", "-version"]).splitlines()[0].decode()
    config = {
        "version": VERSION,
        "ffmpeg": decoder,
        "ffprobe": probe,
        "source_sha256": file_sha256(path),
        "cuts": list(cuts),
        "holds": list(holds),
    }
    if not all(
        isinstance(n, (float, int)) and math.isfinite(n) and n >= 0 for n in [*cuts, *holds]
    ):
        raise ValueError("invalid sampling boundary")
    key = hashlib.sha256(json.dumps(config, sort_keys=True).encode()).hexdigest()
    cache = resolve_bounded_path(cache, for_write=True)
    cache.mkdir(parents=True, exist_ok=True)
    destination = cache / key
    receipt = destination / "frames.json"
    if receipt.is_file():
        saved = json.loads(receipt.read_text())
        if saved["config"] == config and all(
            file_sha256(destination / f["file"]) == f["sha256"] for f in saved["frames"]
        ):
            return saved
        raise ValueError("cached frames failed integrity check")
    metadata = json.loads(
        _call(
            [
                "ffprobe",
                "-v",
                "error",
                *INPUT_OPTIONS,
                "-select_streams",
                "V:0",
                "-show_entries",
                "stream=index,time_base,duration:frame=best_effort_timestamp,duration,pkt_duration",
                "-of",
                "json",
                str(path),
            ]
        )
    )
    if not metadata.get("streams") or not metadata.get("frames"):
        raise ValueError("no usable video stream")
    stream = metadata["streams"][0]
    timebase = Fraction(stream["time_base"])
    frames = metadata["frames"]
    pts = [int(frame["best_effort_timestamp"]) for frame in frames]
    if pts != sorted(pts) or len(set(pts)) != len(pts):
        raise ValueError("presentation timestamps must increase")
    clock = [float((v - pts[0]) * timebase) for v in pts]
    tail = frames[-1].get("duration") or frames[-1].get("pkt_duration")
    duration = clock[-1] + float(int(tail) * timebase) if tail else float(stream["duration"])
    if any(v > duration for v in [*cuts, *holds]):
        raise ValueError("boundary outside the stream")
    targets = sorted(set(sample_times(duration, cuts)) | set(holds))
    selected = [max(0, bisect.bisect_right(clock, t) - 1) for t in targets]
    indices = sorted(set(selected))
    with TemporaryDirectory(dir=cache) as temp:
        pending = Path(temp) / "result"
        pending.mkdir()
        expr = "+".join(f"eq(n\\,{n})" for n in indices)
        _call(
            [
                "ffmpeg",
                "-nostdin",
                "-v",
                "error",
                *INPUT_OPTIONS,
                "-i",
                str(path),
                "-map",
                f"0:{stream['index']}",
                "-vf",
                f"select={expr}",
                "-fps_mode",
                "passthrough",
                "-threads",
                "1",
                "-frames:v",
                str(len(indices)),
                str(pending / "%05d.png"),
            ]
        )
        rows = []
        for t, n in zip(targets, selected):
            name = f"{indices.index(n) + 1:05d}.png"
            rows.append(
                {
                    "requested_seconds": t,
                    "pts": pts[n],
                    "actual_seconds": clock[n],
                    "time_base": str(timebase),
                    "file": name,
                    "sha256": file_sha256(pending / name),
                }
            )
        result = {
            "config": config,
            "cache_key": key,
            "frames": rows,
            "duration": duration,
            "evidence_mode": "local measurement",
            "crop": "full",
            "source": source.name,
            "reason": "decoded frame displayed at requested time",
            "advisory": True,
        }
        (pending / "frames.json").write_text(json.dumps(result, indent=2))
        try:
            pending.rename(destination)
        except OSError:
            if not receipt.is_file():
                raise
            return sample(root, source, cache, cuts, holds)
    return result


def observation_frames(receipt, cache: Path):
    from kubrick.qc.board_pixels import load_rgb

    for row in receipt["frames"]:
        path = cache / receipt["cache_key"] / row["file"]
        if file_sha256(path) != row["sha256"]:
            raise ValueError("decoded frame changed")
        yield Frame(row["file"], row["actual_seconds"], load_rgb(path), row["sha256"])


class LocalRunner:
    """Execute requested local checks using structured parameters, never command text."""

    def __init__(self, root, source, cache, hold_boundaries=()):
        self.root, self.source, self.cache = Path(root), Path(source), Path(cache)
        self.holds = hold_boundaries
        self.observation = None

    def __call__(self, commands):
        path = (self.root / self.source).resolve()
        (scene,) = [c for c in commands if c["kind"] == "scene_detect"]
        self.observation = sample(self.root, self.source, self.cache, scene["cuts"], self.holds)
        args = ["ffmpeg", "-nostdin", "-hide_banner", *INPUT_OPTIONS, "-i", str(path)]
        defects = []
        for c in commands:
            kind = c["kind"]
            if kind == "scene_detect":
                result = subprocess.run(
                    [
                        *args,
                        "-vf",
                        f"select='gt(scene,{c['threshold']})',showinfo",
                        "-an",
                        "-f",
                        "null",
                        "-",
                    ],
                    capture_output=True,
                    timeout=45,
                    check=True,
                )
                actual = [
                    float(v)
                    for v in re.findall(
                        r"pts_time:([\d.eE+-]+)", result.stderr.decode(errors="replace")
                    )
                ]
                for expected in c["cuts"]:
                    if not any(abs(expected - u) <= c["tolerance"] for u in actual):
                        defects.append({"defect_code": "missing_scene_cut",
                                        "t_start": expected, "t_end": expected})
            elif kind == "frame_grab":
                data = _call(
                    [
                        "ffmpeg",
                        "-nostdin",
                        "-v",
                        "error",
                        *INPUT_OPTIONS,
                        "-ss",
                        str(max(0, c["at"])),
                        "-i",
                        str(path),
                        "-frames:v",
                        "1",
                        "-f",
                        "image2pipe",
                        "-c:v",
                        "png",
                        "-",
                    ]
                )
                if not data.startswith(b"\x89PNG"):
                    raise ValueError("frame grab produced no frame")
            elif kind == "start_frame_mae":
                from kubrick.qc.video_cut_qa import MAE_FILTER

                ref = (self.root / c["asset"]).resolve()
                if not ref.is_relative_to(self.root.resolve()) or not ref.is_file():
                    raise ValueError("start-frame reference escapes the project or is missing")
                result = subprocess.run(
                    [
                        "ffmpeg",
                        "-nostdin",
                        "-ss",
                        str(c["at"]),
                        *INPUT_OPTIONS,
                        "-i",
                        str(path),
                        "-protocol_whitelist",
                        "file",
                        "-f",
                        "image2",
                        "-i",
                        str(ref),
                        "-frames:v",
                        "1",
                        "-lavfi",
                        MAE_FILTER,
                        "-f",
                        "null",
                        "-",
                    ],
                    capture_output=True,
                    timeout=45,
                    check=True,
                )
                match = re.search(rb"lavfi.signalstats.YAVG=([\d.]+)", result.stderr)
                if not match:
                    raise ValueError("MAE was not measured")
                if float(match[1]) > 8.0:
                    defects.append({"defect_code": "start_frame_mae", "t_start": c["at"],
                                    "t_end": c["at"], "failed_samples": [c["at"]]})
            else:
                raise ValueError(f"unknown media check {kind}")
        return {"status": "PROPOSED", "defects": defects}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path.cwd())
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--cut", action="append", type=float, default=[])
    parser.add_argument("--hold", action="append", type=float, default=[])
    a = parser.parse_args(argv)
    try:
        result = sample(a.root, a.input, a.out, a.cut, a.hold)
    except (OSError, ValueError, KeyError, subprocess.TimeoutExpired) as exc:
        print(json.dumps({"status": "NOT_COMPUTABLE", "reason": str(exc)}))
        return 1
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
