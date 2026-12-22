"""Local ffmpeg and ffprobe audio probe.

A caller-supplied runner replaces the default subprocess call. Missing
binaries, missing files, and non-finite loudnorm values are NOT_COMPUTABLE.
This module does not open a network connection.
"""
from __future__ import annotations

import json
import math
import re
import shutil
import subprocess
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path

from kubrick.runtime.value_coerce import as_mapping

MAX_PROBE_BYTES = 512 << 20
PROBE_TIMEOUT_SECONDS = 45
_SILENCE = re.compile(
    r"silence_(start|end):\s*([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)"
)
Runner = Callable[[Sequence[str]], Mapping[str, object]]
Which = Callable[[str], str | None]


def _finite_text(value: object) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float, str)):
        return None
    try:
        number = float(value)
    except ValueError:
        return None
    return number if math.isfinite(number) else None


def _subprocess_runner(argv: Sequence[str]) -> Mapping[str, object]:
    completed = subprocess.run(
        list(argv),
        capture_output=True,
        timeout=PROBE_TIMEOUT_SECONDS,
        check=False,
    )
    return {
        "returncode": completed.returncode,
        "stdout": completed.stdout.decode("utf-8", errors="replace"),
        "stderr": completed.stderr.decode("utf-8", errors="replace"),
    }


def ffprobe_argv(source: str) -> list[str]:
    return [
        "ffprobe", "-v", "error", "-print_format", "json",
        "-show_streams", "-show_format", source,
    ]


def loudnorm_argv(source: str) -> list[str]:
    return [
        "ffmpeg", "-hide_banner", "-nostats", "-nostdin", "-i", source,
        "-af", "loudnorm=print_format=json:dual_mono=true", "-f", "null", "-",
    ]


def silencedetect_argv(source: str) -> list[str]:
    return [
        "ffmpeg", "-hide_banner", "-nostats", "-nostdin", "-i", source,
        "-af", "silencedetect=noise=-50dB:d=0.2", "-f", "null", "-",
    ]


def _closed(code: str, message: str) -> dict[str, object]:
    return {
        "status": "NOT_COMPUTABLE",
        "code": code,
        "message": message,
        "measurements": None,
    }


def _json_object(text: str, needle: str) -> Mapping[str, object] | None:
    decoder = json.JSONDecoder()
    start = 0
    while True:
        index = text.find("{", start)
        if index < 0:
            return None
        try:
            value, _offset = decoder.raw_decode(text[index:])
        except json.JSONDecodeError:
            start = index + 1
            continue
        if isinstance(value, Mapping) and needle in value:
            return value
        start = index + 1


def _stream(payload: Mapping[str, object], codec: str) -> Mapping[str, object] | None:
    streams = payload.get("streams")
    if not isinstance(streams, list):
        return None
    for item in streams:
        if isinstance(item, Mapping) and item.get("codec_type") == codec:
            return item
    return None


def _silence_spans(text: str, audio_duration: float | None) -> list[dict[str, float]] | None:
    spans: list[dict[str, float]] = []
    pending: float | None = None
    for kind, raw in _SILENCE.findall(text):
        number = _finite_text(raw)
        if number is None:
            return None
        if kind == "start":
            if pending is not None:
                return None
            pending = number
            continue
        if pending is None or number < pending:
            return None
        spans.append({"start": pending, "end": number})
        pending = None
    if pending is None:
        return spans
    if audio_duration is None or audio_duration < pending:
        return None
    spans.append({"start": pending, "end": audio_duration})
    return spans


def _parse_probe(
    probe: Mapping[str, object],
    loudnorm: Mapping[str, object],
    silence: Mapping[str, object],
) -> dict[str, object]:
    stdout = probe.get("stdout")
    payload = _json_object(stdout if isinstance(stdout, str) else "", "streams")
    if payload is None:
        return _closed("PROBE_FAILED", "ffprobe did not return stream JSON")
    audio = _stream(payload, "audio")
    if audio is None:
        return _closed("MEASUREMENT_MISSING", "ffprobe found no audio stream")
    sample_rate = _finite_text(audio.get("sample_rate"))
    if sample_rate is None or not sample_rate.is_integer():
        return _closed("MEASUREMENT_MISSING", "audio sample rate is missing")
    duration = _finite_text(audio.get("duration"))
    if duration is None:
        format_info = as_mapping(payload.get("format"))
        duration = _finite_text(format_info.get("duration") if format_info else None)
    if duration is None:
        return _closed("MEASUREMENT_MISSING", "audio duration is missing")
    video = _stream(payload, "video")
    video_duration = _finite_text(video.get("duration")) if video is not None else None
    if video is not None and video_duration is None:
        return _closed("MEASUREMENT_MISSING", "video duration is missing")
    stderr = loudnorm.get("stderr")
    levels = _json_object(stderr if isinstance(stderr, str) else "", "input_i")
    if levels is None:
        return _closed("PROBE_FAILED", "loudnorm did not return JSON")
    integrated = _finite_text(levels.get("input_i"))
    peak = _finite_text(levels.get("input_tp"))
    if integrated is None or peak is None:
        return _closed("MEASUREMENT_MISSING", "integrated loudness or true peak is not finite")
    silence_text = silence.get("stderr")
    spans = _silence_spans(silence_text if isinstance(silence_text, str) else "", duration)
    if spans is None:
        return _closed("MEASUREMENT_MISSING", "silence spans are not computable")
    return {
        "status": "OBSERVED",
        "code": "OBSERVED",
        "message": "audio probe measurements are observed",
        "measurements": {
            "integrated_lufs": integrated,
            "true_peak_dbtp": peak,
            "sample_rate_hz": int(sample_rate),
            "audio_duration_seconds": duration,
            "video_duration_seconds": video_duration,
            "silence_spans": spans,
            "evidence": "OBSERVED",
        },
    }


def measure_audio(
    source: object,
    *,
    runner: Runner | None = None,
    which: Which | None = None,
) -> dict[str, object]:
    """Probe one local input. Missing tools or files are NOT_COMPUTABLE."""
    if not isinstance(source, str) or not source.strip():
        return _closed("INPUT_MISSING", "audio input is missing")
    if runner is None:
        finder = which or shutil.which
        if finder("ffmpeg") is None or finder("ffprobe") is None:
            return _closed("PROBE_UNAVAILABLE", "ffmpeg or ffprobe is unavailable")
        path = Path(source)
        if not path.is_file():
            return _closed("INPUT_MISSING", "audio input is missing")
        try:
            size = path.stat().st_size
        except OSError:
            return _closed("INPUT_MISSING", "audio input is missing")
        if size > MAX_PROBE_BYTES:
            return _closed("INPUT_MISSING", "audio input is larger than 512 MiB")
        runner = _subprocess_runner
    captured: list[Mapping[str, object]] = []
    commands = (ffprobe_argv(source), loudnorm_argv(source), silencedetect_argv(source))
    for argv in commands:
        try:
            result = runner(argv)
        except (OSError, subprocess.TimeoutExpired) as exc:
            return _closed("PROBE_FAILED", f"audio probe failed: {exc}")
        if not isinstance(result, Mapping) or result.get("returncode") != 0:
            return _closed("PROBE_FAILED", "audio probe command failed")
        captured.append(result)
    return _parse_probe(captured[0], captured[1], captured[2])
