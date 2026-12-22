"""Audio take QC. Fixture measurements and a fake ffmpeg runner."""
from __future__ import annotations

import json
import math
import shutil
import stat
import struct
import sys
import wave
from collections.abc import Mapping, Sequence
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.qc.audio_take_qc import measure_audio, qc_audio_take, score_audio_take  # noqa: E402

LOUDNORM = """
[Parsed_loudnorm_0 @ 0x1]
{
	"input_i" : "-14.20",
	"input_tp" : "-1.50",
	"input_lra" : "4.00",
	"input_thresh" : "-24.00",
	"output_i" : "-14.00",
	"output_tp" : "-1.00",
	"output_lra" : "3.50",
	"output_thresh" : "-24.00",
	"normalization_type" : "dynamic",
	"target_offset" : "0.20"
}
"""
PROBE = {
    "streams": [
        {"codec_type": "audio", "sample_rate": "48000", "duration": "4.000000"},
        {"codec_type": "video", "duration": "4.010000"},
    ],
    "format": {"duration": "4.010000"},
}
SILENCE = (
    "[silencedetect @ 0x1] silence_start: 0\n"
    "[silencedetect @ 0x1] silence_end: 0.10 | silence_duration: 0.10\n"
)


def contract(**overrides: object) -> dict[str, object]:
    base: dict[str, object] = {
        "shot_id": "shot-1",
        "integrated_lufs": -14.0,
        "lufs_tolerance": 1.0,
        "true_peak_dbtp_max": -1.0,
        "sample_rate_hz": 48000,
        "max_silence_seconds": 0.5,
        "max_av_drift_seconds": 0.04,
        "shot_duration_seconds": 4.0,
        "clipping_forbidden": True,
    }
    base.update(overrides)
    return base


def measurements(**overrides: object) -> dict[str, object]:
    base: dict[str, object] = {
        "integrated_lufs": -14.2,
        "true_peak_dbtp": -1.5,
        "sample_rate_hz": 48000,
        "audio_duration_seconds": 4.0,
        "video_duration_seconds": 4.01,
        "silence_spans": [{"start": 0.0, "end": 0.1}],
        "clipping_samples": 0,
    }
    base.update(overrides)
    return base


def _codes(report: Mapping[str, object]) -> list[str]:
    defects = report["defects"]
    assert isinstance(defects, list)
    return [str(item["defect_code"]) for item in defects if isinstance(item, Mapping)]


def test_clean_fixture_passes_and_stays_proposed() -> None:
    report = score_audio_take(contract(), measurements(), lifecycle="QC_RUNNING")
    assert report["status"] == "PROPOSED"
    assert report["authority"] == "PROPOSED"
    assert report["lifecycle"] == "PASSED"
    assert report["defects"] == []
    observed = report["measurements"]
    assert isinstance(observed, dict)
    assert observed["evidence"] == "OBSERVED"
    assert observed["integrated_lufs"] == -14.2
    assert observed["true_peak_dbtp"] == -1.5


def test_lufs_and_true_peak_defects_keep_observed_values() -> None:
    report = score_audio_take(
        contract(),
        measurements(integrated_lufs=-20.0, true_peak_dbtp=-0.2),
        lifecycle="QC_RUNNING",
    )
    assert report["status"] == "PROPOSED"
    assert report["lifecycle"] == "FAILED"
    assert _codes(report) == ["LUFS_OUT_OF_RANGE", "TRUE_PEAK_EXCEEDED"]
    observed = report["measurements"]
    assert isinstance(observed, dict)
    assert observed["evidence"] == "OBSERVED"
    assert observed["integrated_lufs"] == -20.0


def test_omitted_lufs_tolerance_defaults_to_one_lu() -> None:
    body = contract()
    del body["lufs_tolerance"]
    held = score_audio_take(body, measurements(integrated_lufs=-15.0), lifecycle="QC_RUNNING")
    assert held["lifecycle"] == "PASSED"
    missed = score_audio_take(body, measurements(integrated_lufs=-15.2), lifecycle="QC_RUNNING")
    assert _codes(missed) == ["LUFS_OUT_OF_RANGE"]


def test_lufs_tolerance_is_inclusive() -> None:
    assert score_audio_take(
        contract(), measurements(integrated_lufs=-15.0), lifecycle="QC_RUNNING",
    )["lifecycle"] == "PASSED"
    failed = score_audio_take(
        contract(), measurements(integrated_lufs=-15.01), lifecycle="QC_RUNNING",
    )
    assert _codes(failed) == ["LUFS_OUT_OF_RANGE"]


def test_true_peak_at_the_ceiling_passes() -> None:
    report = score_audio_take(
        contract(), measurements(true_peak_dbtp=-1.0), lifecycle="QC_RUNNING",
    )
    assert "TRUE_PEAK_EXCEEDED" not in _codes(report)


def test_clipping_from_samples_and_from_a_hot_peak() -> None:
    samples = score_audio_take(
        contract(), measurements(clipping_samples=2), lifecycle="QC_RUNNING",
    )
    assert _codes(samples) == ["CLIPPING"]
    hot = score_audio_take(
        contract(), measurements(true_peak_dbtp=0.2), lifecycle="QC_RUNNING",
    )
    assert _codes(hot) == ["TRUE_PEAK_EXCEEDED", "CLIPPING"]


def test_sample_rate_silence_and_duration_drift() -> None:
    rate = score_audio_take(
        contract(), measurements(sample_rate_hz=44100), lifecycle="QC_RUNNING",
    )
    assert _codes(rate) == ["SAMPLE_RATE_MISMATCH"]
    quiet = score_audio_take(
        contract(),
        measurements(silence_spans=[{"start": 0.0, "end": 1.2}]),
        lifecycle="QC_RUNNING",
    )
    assert _codes(quiet) == ["SILENCE_ANOMALY"]
    drift = score_audio_take(
        contract(),
        measurements(audio_duration_seconds=4.2, video_duration_seconds=4.0),
        lifecycle="QC_RUNNING",
    )
    assert _codes(drift) == ["AV_DURATION_DRIFT"]


def test_video_duration_wins_over_the_shot_clock() -> None:
    report = score_audio_take(
        contract(shot_duration_seconds=4.0),
        measurements(audio_duration_seconds=4.0, video_duration_seconds=5.0),
        lifecycle="QC_RUNNING",
    )
    assert _codes(report) == ["AV_DURATION_DRIFT"]


def test_shot_clock_is_the_fallback_without_a_video_stream() -> None:
    clean = score_audio_take(
        contract(shot_duration_seconds=4.0),
        measurements(audio_duration_seconds=4.0, video_duration_seconds=None),
        lifecycle="QC_RUNNING",
    )
    assert clean["lifecycle"] == "PASSED"
    drifted = score_audio_take(
        contract(shot_duration_seconds=4.0),
        measurements(audio_duration_seconds=4.2, video_duration_seconds=None),
        lifecycle="QC_RUNNING",
    )
    assert _codes(drifted) == ["AV_DURATION_DRIFT"]


def test_omitted_silence_spans_are_not_an_empty_observation() -> None:
    omitted = score_audio_take(
        {"shot_id": "s", "max_silence_seconds": 0.5},
        {},
        lifecycle="QC_RUNNING",
    )
    assert omitted["code"] == "MEASUREMENT_MISSING"
    assert "silence_spans" in str(omitted["message"])
    quiet = score_audio_take(
        contract(),
        measurements(silence_spans=[]),
        lifecycle="QC_RUNNING",
    )
    assert quiet["code"] == "PASSED"


def test_missing_measurement_is_not_a_pass() -> None:
    report = score_audio_take(
        contract(),
        measurements(integrated_lufs=None),
        lifecycle="QC_RUNNING",
    )
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["lifecycle"] == "NOT_COMPUTABLE"
    assert report["code"] == "MEASUREMENT_MISSING"
    assert "integrated_lufs" in str(report["message"])
    assert report["defects"] == []


def test_non_numeric_lufs_target_is_not_a_qc_failure() -> None:
    report = score_audio_take(
        {"shot_id": "S1", "integrated_lufs": "oops"},
        measurements(),
        lifecycle="QC_RUNNING",
    )
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["lifecycle"] == "NOT_COMPUTABLE"
    assert report["code"] == "CONTRACT_INVALID"
    assert report["defects"] == []
    assert "integrated_lufs" in str(report["message"])


def test_empty_contract_and_bad_shot_id_fail_closed() -> None:
    empty = score_audio_take({"shot_id": "shot-1"}, measurements(), lifecycle="QC_RUNNING")
    assert empty["code"] == "CONTRACT_EMPTY"
    blank = score_audio_take(contract(shot_id="  "), measurements(), lifecycle="QC_RUNNING")
    assert blank["status"] == "NOT_COMPUTABLE"
    assert blank["code"] == "CONTRACT_INVALID"


def test_non_finite_measurement_fails_closed() -> None:
    report = score_audio_take(
        contract(),
        measurements(integrated_lufs=math.inf),
        lifecycle="QC_RUNNING",
    )
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["code"] == "MEASUREMENT_MISSING"


def test_inverted_silence_span_fails_closed() -> None:
    report = score_audio_take(
        contract(),
        measurements(silence_spans=[{"start": 1.0, "end": 0.2}]),
        lifecycle="QC_RUNNING",
    )
    assert report["status"] == "NOT_COMPUTABLE"


def test_qc_cannot_start_before_approval() -> None:
    report = score_audio_take(contract(), measurements(), lifecycle="UNSCORED")
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["lifecycle"] == "UNSCORED"
    assert report["code"] == "DISALLOWED_TRANSITION"
    assert report["measurements"] is None
    trace = report["trace"]
    assert isinstance(trace, list) and trace[0]["accepted"] is False
    assert trace[0]["event"] == "START_QC"


def test_placeholder_lifecycle_can_reach_passed() -> None:
    report = score_audio_take(contract(), measurements(), lifecycle="PLACEHOLDER_ONLY")
    assert report["lifecycle"] == "PASSED"
    trace = report["trace"]
    assert isinstance(trace, list)
    assert [item["event"] for item in trace] == ["START_QC", "RECORD_PASS"]
    assert all(item["accepted"] is True for item in trace)


def _runner(calls: list[list[str]], source: str):
    def run(argv: Sequence[str]) -> Mapping[str, object]:
        calls.append(list(argv))
        if argv[0] == "ffprobe":
            return {"returncode": 0, "stdout": json.dumps(PROBE), "stderr": ""}
        if any("loudnorm" in arg for arg in argv):
            return {"returncode": 0, "stdout": "", "stderr": LOUDNORM}
        if any("silencedetect" in arg for arg in argv):
            return {"returncode": 0, "stdout": "", "stderr": SILENCE}
        raise AssertionError(list(argv))

    return run


def test_fake_probe_parses_observed_measurements_without_a_shell() -> None:
    calls: list[list[str]] = []
    source = 'shot "a".wav'
    probed = measure_audio(source, runner=_runner(calls, source))
    assert probed["status"] == "OBSERVED"
    found = probed["measurements"]
    assert isinstance(found, dict)
    assert found["evidence"] == "OBSERVED"
    assert found["integrated_lufs"] == -14.2
    assert found["true_peak_dbtp"] == -1.5
    assert found["sample_rate_hz"] == 48000
    assert found["audio_duration_seconds"] == 4.0
    assert found["video_duration_seconds"] == 4.01
    spans = found["silence_spans"]
    assert isinstance(spans, list) and spans[0]["end"] == 0.1
    assert [call[0] for call in calls] == ["ffprobe", "ffmpeg", "ffmpeg"]
    for call in calls:
        assert source in call
        assert call[call.index("-i") + 1] == source if "-i" in call else True
        assert all(";" not in arg and "|" not in arg for arg in call)


def test_probe_stops_after_the_first_nonzero_exit() -> None:
    calls: list[list[str]] = []

    def run(argv: Sequence[str]) -> Mapping[str, object]:
        calls.append(list(argv))
        return {"returncode": 1, "stdout": "", "stderr": "boom"}

    probed = measure_audio("take.wav", runner=run)
    assert probed["status"] == "NOT_COMPUTABLE"
    assert probed["code"] == "PROBE_FAILED"
    assert len(calls) == 1


def test_open_silence_closes_at_the_audio_duration() -> None:
    def run(argv: Sequence[str]) -> Mapping[str, object]:
        if argv[0] == "ffprobe":
            return {"returncode": 0, "stdout": json.dumps(PROBE), "stderr": ""}
        if any("loudnorm" in arg for arg in argv):
            return {"returncode": 0, "stdout": "", "stderr": LOUDNORM}
        return {
            "returncode": 0,
            "stdout": "",
            "stderr": "[silencedetect @ 0x1] silence_start: 3.5\n",
        }

    probed = measure_audio("take.wav", runner=run)
    found = probed["measurements"]
    assert isinstance(found, dict)
    assert found["silence_spans"] == [{"start": 3.5, "end": 4.0}]


def test_missing_binary_does_not_need_a_runner() -> None:
    probed = measure_audio("take.wav", which=lambda _name: None)
    assert probed["status"] == "NOT_COMPUTABLE"
    assert probed["code"] == "PROBE_UNAVAILABLE"


def test_missing_file_fails_closed_before_a_real_probe() -> None:
    probed = measure_audio("/no/such/kubrick-audio.wav", which=lambda _name: "/usr/bin/ffmpeg")
    assert probed["code"] == "INPUT_MISSING"


def test_file_over_512_mib_fails_closed_before_a_probe(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch,
) -> None:
    source = tmp_path / "take.wav"
    source.write_bytes(b"not-read")
    original = Path.stat

    def oversized(self: Path, *, follow_symlinks: bool = True) -> object:
        if self == source:
            return type("Stat", (), {"st_mode": stat.S_IFREG, "st_size": (512 << 20) + 1})()
        return original(self, follow_symlinks=follow_symlinks)

    def refuse_probe(*_args: object, **_kwargs: object) -> object:
        raise AssertionError("probe ran")

    monkeypatch.setattr(Path, "stat", oversized)
    monkeypatch.setattr("kubrick.qc.audio_probe.subprocess.run", refuse_probe)
    probed = measure_audio(str(source), which=lambda _name: "/usr/bin/ffmpeg")
    assert probed["code"] == "INPUT_MISSING"
    assert "512 MiB" in str(probed["message"])


def test_blank_input_fails_closed() -> None:
    assert measure_audio("  ", runner=lambda _argv: {"returncode": 0})["code"] == "INPUT_MISSING"


def test_non_finite_loudnorm_is_not_computable() -> None:
    broken = LOUDNORM.replace('"-14.20"', '"-inf"')

    def run(argv: Sequence[str]) -> Mapping[str, object]:
        if argv[0] == "ffprobe":
            return {"returncode": 0, "stdout": json.dumps(PROBE), "stderr": ""}
        if any("loudnorm" in arg for arg in argv):
            return {"returncode": 0, "stdout": "", "stderr": broken}
        return {"returncode": 0, "stdout": "", "stderr": SILENCE}

    probed = measure_audio("take.wav", runner=run)
    assert probed["status"] == "NOT_COMPUTABLE"
    assert probed["code"] == "MEASUREMENT_MISSING"


def test_qc_file_uses_the_fake_probe_from_a_placeholder() -> None:
    report = qc_audio_take(
        contract(),
        'shot "a".wav',
        lifecycle="PLACEHOLDER_ONLY",
        runner=_runner([], 'shot "a".wav'),
    )
    assert report["status"] == "PROPOSED"
    assert report["lifecycle"] == "PASSED"
    observed = report["measurements"]
    assert isinstance(observed, dict)
    assert observed["evidence"] == "OBSERVED"


def _tone(path: Path) -> None:
    rate = 48000
    count = rate * 2
    with wave.open(str(path), "w") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(2)
        handle.setframerate(rate)
        frames = bytearray()
        for index in range(count):
            sample = 0
            if index >= int(0.4 * rate):
                sample = int(8000 * math.sin(2 * math.pi * 440 * index / rate))
            frames += struct.pack("<h", sample)
        handle.writeframes(frames)


@pytest.mark.skipif(
    shutil.which("ffmpeg") is None or shutil.which("ffprobe") is None,
    reason="ffmpeg",
)
def test_local_ffmpeg_probe_observes_a_generated_tone(tmp_path: Path) -> None:
    path = tmp_path / "tone.wav"
    _tone(path)
    report = qc_audio_take(
        {
            "shot_id": "tone",
            "sample_rate_hz": 48000,
            "max_av_drift_seconds": 0.05,
            "shot_duration_seconds": 2.0,
            "integrated_lufs": -14.0,
            "lufs_tolerance": 5.0,
            "true_peak_dbtp_max": -1.0,
            "max_silence_seconds": 0.5,
            "clipping_forbidden": True,
        },
        str(path),
        lifecycle="PLACEHOLDER_ONLY",
    )
    assert report["status"] == "PROPOSED", report
    assert report["lifecycle"] == "PASSED", report
    observed = report["measurements"]
    assert isinstance(observed, dict)
    assert observed["evidence"] == "OBSERVED"
    assert observed["sample_rate_hz"] == 48000
    assert abs(float(observed["audio_duration_seconds"]) - 2.0) < 0.02
    spans = observed["silence_spans"]
    assert isinstance(spans, list) and spans
    assert float(spans[0]["end"]) - float(spans[0]["start"]) > 0.3
