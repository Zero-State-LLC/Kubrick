"""Local audio take QC.

Measurements are judged against a shot contract. The probe itself is
audio_probe. A computed report stays PROPOSED. PASSED and FAILED are
lifecycle states.
"""
from __future__ import annotations

import math
from collections.abc import Mapping

from kubrick.qc.audio_probe import Runner, Which, measure_audio
from kubrick.qc.audio_take_lifecycle import reduce_audio_take
from kubrick.runtime.value_coerce import as_mapping, as_number

DEFAULT_LUFS_TOLERANCE = 1.0
_CHECK_ORDER = (
    "LUFS_OUT_OF_RANGE",
    "TRUE_PEAK_EXCEEDED",
    "CLIPPING",
    "SILENCE_ANOMALY",
    "SAMPLE_RATE_MISMATCH",
    "AV_DURATION_DRIFT",
)


def _finite(value: object) -> float | None:
    number = as_number(value)
    if number is None or not math.isfinite(number):
        return None
    return number


def _trace_step(result: Mapping[str, object]) -> dict[str, object]:
    return {key: result[key] for key in ("from", "event", "state", "accepted", "code")}


def _shot_id(contract: Mapping[str, object]) -> str | None:
    shot = contract.get("shot_id")
    if not isinstance(shot, str) or not shot.strip():
        return None
    return shot.strip()


def _contract_problem(contract: object) -> tuple[str, str] | None:
    found = as_mapping(contract)
    if found is None or _shot_id(found) is None:
        return "CONTRACT_INVALID", "audio contract needs a shot id"
    if "lufs_tolerance" in found:
        tolerance = _finite(found.get("lufs_tolerance"))
        if tolerance is None or tolerance < 0:
            return "CONTRACT_INVALID", "lufs tolerance is not a finite non-negative number"
    if "clipping_forbidden" in found and not isinstance(found.get("clipping_forbidden"), bool):
        return "CONTRACT_INVALID", "clipping_forbidden must be a boolean"
    numeric_keys = (
        "integrated_lufs",
        "true_peak_dbtp_max",
        "max_silence_seconds",
        "max_av_drift_seconds",
        "shot_duration_seconds",
    )
    for key in numeric_keys:
        if key not in found:
            continue
        number = _finite(found.get(key))
        if number is None:
            return "CONTRACT_INVALID", f"{key} is not a finite number"
    if "sample_rate_hz" in found:
        rate = _finite(found.get("sample_rate_hz"))
        if rate is None or not rate.is_integer():
            return "CONTRACT_INVALID", "sample rate is not an integer"
    if not _active_checks(found):
        return "CONTRACT_EMPTY", "audio contract names no checks"
    return None


def _active_checks(contract: Mapping[str, object]) -> list[str]:
    checks: list[str] = []
    if "integrated_lufs" in contract:
        checks.append("lufs")
    if "true_peak_dbtp_max" in contract:
        checks.append("peak")
    if contract.get("clipping_forbidden") is True:
        checks.append("clipping")
    if "sample_rate_hz" in contract:
        checks.append("sample_rate")
    if "max_silence_seconds" in contract:
        checks.append("silence")
    if "max_av_drift_seconds" in contract:
        checks.append("drift")
    return checks


def _spans(value: object) -> list[tuple[float, float]] | None:
    if not isinstance(value, list):
        return None
    spans: list[tuple[float, float]] = []
    for item in value:
        row = as_mapping(item)
        if row is None:
            return None
        start, end = _finite(row.get("start")), _finite(row.get("end"))
        if start is None or end is None or end < start:
            return None
        spans.append((start, end))
    return spans


def _reference(contract: Mapping[str, object], measurements: Mapping[str, object]) -> float | None:
    video = measurements.get("video_duration_seconds")
    if "video_duration_seconds" in measurements and video is not None:
        return _finite(video)
    if "shot_duration_seconds" in contract:
        return _finite(contract.get("shot_duration_seconds"))
    return None


def _judge(
    contract: Mapping[str, object], measurements: object,
) -> tuple[list[dict[str, object]] | None, str | None]:
    """Return defects, or None and a missing-field name when a check cannot run."""
    found = as_mapping(measurements)
    if found is None:
        return None, "measurements"
    checks = set(_active_checks(contract))
    lufs = peak = None
    if "lufs" in checks:
        lufs = _finite(found.get("integrated_lufs"))
        if lufs is None:
            return None, "integrated_lufs"
    if "peak" in checks or "clipping" in checks:
        peak = _finite(found.get("true_peak_dbtp"))
        if peak is None:
            return None, "true_peak_dbtp"
    rate = None
    if "sample_rate" in checks:
        rate = _finite(found.get("sample_rate_hz"))
        if rate is None or not rate.is_integer():
            return None, "sample_rate_hz"
    spans = None
    if "silence" in checks:
        if "silence_spans" not in found:
            return None, "silence_spans"
        spans = _spans(found.get("silence_spans"))
        if spans is None:
            return None, "silence_spans"
    audio_duration = reference = None
    if "drift" in checks:
        audio_duration = _finite(found.get("audio_duration_seconds"))
        reference = _reference(contract, found)
        if audio_duration is None or reference is None:
            if audio_duration is None:
                return None, "audio_duration_seconds"
            return None, "video_duration_seconds"
    samples = 0
    if "clipping_samples" in found and found.get("clipping_samples") is not None:
        counted = _finite(found.get("clipping_samples"))
        if counted is None or counted < 0 or not counted.is_integer():
            return None, "clipping_samples"
        samples = int(counted)
    defects: dict[str, dict[str, object]] = {}
    if lufs is not None:
        target = _finite(contract.get("integrated_lufs"))
        tolerance = (
            _finite(contract.get("lufs_tolerance"))
            if "lufs_tolerance" in contract else DEFAULT_LUFS_TOLERANCE
        )
        if target is None or tolerance is None or abs(lufs - target) > tolerance:
            defects["LUFS_OUT_OF_RANGE"] = _defect("LUFS_OUT_OF_RANGE", lufs, target)
    if peak is not None and "peak" in checks:
        ceiling = _finite(contract.get("true_peak_dbtp_max"))
        if ceiling is None or peak > ceiling:
            defects["TRUE_PEAK_EXCEEDED"] = _defect("TRUE_PEAK_EXCEEDED", peak, ceiling)
    if "clipping" in checks and peak is not None and (peak >= 0 or samples > 0):
        defects["CLIPPING"] = _defect("CLIPPING", samples or peak, 0)
    if spans is not None:
        limit = _finite(contract.get("max_silence_seconds"))
        if limit is None or any(end - start > limit for start, end in spans):
            defects["SILENCE_ANOMALY"] = _defect("SILENCE_ANOMALY", spans, limit)
    if rate is not None:
        expected = _finite(contract.get("sample_rate_hz"))
        if expected is None or int(rate) != int(expected):
            defects["SAMPLE_RATE_MISMATCH"] = _defect("SAMPLE_RATE_MISMATCH", int(rate), expected)
    if audio_duration is not None and reference is not None:
        limit = _finite(contract.get("max_av_drift_seconds"))
        if limit is None or abs(audio_duration - reference) > limit:
            defects["AV_DURATION_DRIFT"] = _defect(
                "AV_DURATION_DRIFT", audio_duration - reference, limit,
            )
    return [defects[code] for code in _CHECK_ORDER if code in defects], None


def _defect(code: str, observed: object, expected: object) -> dict[str, object]:
    return {
        "defect_code": code,
        "hold_id": "audio",
        "observed": observed,
        "expected": expected,
    }


def _keep_measurements(status: str, code: str) -> bool:
    return status == "PROPOSED" or code == "MEASUREMENT_MISSING"


def _observed(measurements: object) -> dict[str, object] | None:
    found = as_mapping(measurements)
    if found is None:
        return None
    copied = dict(found)
    copied["evidence"] = "OBSERVED"
    return copied


def _qc_report(
    *,
    status: str,
    lifecycle: str,
    code: str,
    message: str | None,
    trace: list[dict[str, object]],
    defects: list[dict[str, object]] | None = None,
    measurements: object = None,
    shot_id: str | None = None,
) -> dict[str, object]:
    report: dict[str, object] = {
        "status": status,
        "authority": status,
        "lifecycle": lifecycle,
        "code": code,
        "defects": defects or [],
        "measurements": _observed(measurements) if _keep_measurements(status, code) else None,
        "trace": trace,
    }
    if shot_id:
        report["shot_id"] = shot_id
    if message:
        report["message"] = message
    return report


def score_audio_take(
    contract: object,
    measurements: object,
    *,
    lifecycle: object,
) -> dict[str, object]:
    """Judge measurements. QC starts only from an approved render or a placeholder."""
    trace: list[dict[str, object]] = []
    state = lifecycle if isinstance(lifecycle, str) else ""

    def fire(event: str) -> Mapping[str, object]:
        nonlocal state
        result = reduce_audio_take(state, event)
        trace.append(_trace_step(result))
        if result.get("accepted") is True:
            state = str(result["state"])
        return result

    if state in {"APPROVED_FOR_RENDER", "PLACEHOLDER_ONLY"}:
        fire("START_QC")
    elif state != "QC_RUNNING":
        fire("START_QC")
        return _qc_report(
            status="NOT_COMPUTABLE",
            lifecycle=state,
            code="DISALLOWED_TRANSITION",
            message="QC cannot start before the audio take is approved or marked placeholder only",
            trace=trace,
        )
    problem = _contract_problem(contract)
    found_contract = as_mapping(contract)
    shot = _shot_id(found_contract) if found_contract is not None else None
    if problem is not None:
        code, message = problem
        fire("RECORD_NOT_COMPUTABLE")
        return _qc_report(
            status="NOT_COMPUTABLE",
            lifecycle=state,
            code=code,
            message=message,
            trace=trace,
            shot_id=shot,
        )
    assert found_contract is not None
    defects, missing = _judge(found_contract, measurements)
    if missing is not None or defects is None:
        fire("RECORD_NOT_COMPUTABLE")
        return _qc_report(
            status="NOT_COMPUTABLE",
            lifecycle=state,
            code="MEASUREMENT_MISSING",
            message=f"{missing or 'measurements'} is missing",
            trace=trace,
            measurements=measurements,
            shot_id=shot,
        )
    if defects:
        fire("RECORD_FAIL")
        return _qc_report(
            status="PROPOSED",
            lifecycle=state,
            code="FAILED",
            message=None,
            trace=trace,
            defects=defects,
            measurements=measurements,
            shot_id=shot,
        )
    fire("RECORD_PASS")
    return _qc_report(
        status="PROPOSED",
        lifecycle=state,
        code="PASSED",
        message=None,
        trace=trace,
        measurements=measurements,
        shot_id=shot,
    )


def qc_audio_take(
    contract: object,
    source: object,
    *,
    lifecycle: object,
    runner: Runner | None = None,
    which: Which | None = None,
) -> dict[str, object]:
    """Probe a file, then score it. A failed probe is not a pass."""
    probed = measure_audio(source, runner=runner, which=which)
    if probed.get("status") != "OBSERVED":
        traced = score_audio_take(contract, None, lifecycle=lifecycle)
        if traced.get("code") == "DISALLOWED_TRANSITION":
            return traced
        traced["code"] = probed.get("code")
        traced["message"] = probed.get("message")
        traced["measurements"] = None
        return traced
    return score_audio_take(contract, probed.get("measurements"), lifecycle=lifecycle)
