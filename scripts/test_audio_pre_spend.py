"""Audio pre-spend routing. No network and no paid provider call."""
from __future__ import annotations

import socket
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.gates.audio_pre_spend import route_audio, route_elevenlabs  # noqa: E402
from kubrick.providers.video_cues import cue_sheet, estimate  # noqa: E402
from kubrick.qc.audio_take_qc import score_audio_take  # noqa: E402

CONTRACT = {"shot_id": "shot-1"}
PLAN = {"edit_plan": [{"shot": "01", "in": 0, "out": 4}], "final_clock": 4}
DOCUMENT = {
    "frames": [{
        "frame_id": "f1",
        "shot_id": "01",
        "speech_lines": ["host: Hello"],
    }],
    "characters": {"host": {"voice": {"speaks": True, "library_id": "lib-1"}}},
    "elevenlabs": {"credits_per_character": 1.0},
}


def _events(result: dict[str, object]) -> list[str]:
    trace = result["trace"]
    assert isinstance(trace, list)
    return [str(item["event"]) for item in trace if isinstance(item, dict)]


def test_placeholder_is_zero_spend_and_does_not_open_a_socket(monkeypatch) -> None:
    def explode(*_args: object, **_kwargs: object) -> None:
        raise AssertionError("network")

    monkeypatch.setattr(socket, "socket", explode)
    result = route_audio({
        "provider": "local_placeholder",
        "contract": CONTRACT,
        "estimate_credits": 40,
        "consent": False,
    })
    assert result["status"] == "PROPOSED"
    assert result["authority"] == "PROPOSED"
    assert result["lifecycle"] == "PLACEHOLDER_ONLY"
    assert result["executes"] is False
    spend = result["spend"]
    assert isinstance(spend, dict)
    assert spend["credits"] == 0
    assert spend["live_call"] is False
    asset = result["asset"]
    assert isinstance(asset, dict)
    assert asset["kind"] == "procedural_silence"
    assert asset["label"] == "PLACEHOLDER"


def test_procedural_placeholder_is_a_tone_descriptor() -> None:
    result = route_audio({"provider": "procedural", "contract": CONTRACT})
    assert result["lifecycle"] == "PLACEHOLDER_ONLY"
    asset = result["asset"]
    assert isinstance(asset, dict) and asset["kind"] == "procedural_tone"
    spend = result["spend"]
    assert isinstance(spend, dict) and spend["credits"] == 0


def test_elevenlabs_without_boolean_consent_is_not_computable() -> None:
    for consent in (False, "true", "yes", 1, None):
        result = route_audio({
            "provider": "elevenlabs",
            "contract": CONTRACT,
            "estimate_credits": 12,
            "credit_check": "pass",
            "consent": consent,
        })
        assert result["status"] == "NOT_COMPUTABLE", consent
        assert result["lifecycle"] == "NOT_COMPUTABLE"
        assert result["code"] == "PRE_SPEND_REFUSED"
        spend = result["spend"]
        assert isinstance(spend, dict)
        assert spend["credits"] is None
        assert spend["live_call"] is False
        assert result["executes"] is False
        assert _events(result)[-2:] == ["APPROVE_PAID", "DENY_PAID"]


def test_missing_paid_estimate_is_not_zero() -> None:
    result = route_audio({
        "provider": "elevenlabs",
        "contract": CONTRACT,
        "consent": True,
        "credit_check": "pass",
    })
    assert result["code"] == "CREDITS_NOT_COMPUTABLE"
    spend = result["spend"]
    assert isinstance(spend, dict) and spend["credits"] is None


def test_negative_and_non_finite_estimates_are_not_computable() -> None:
    for credits in (-1, float("inf"), True, "12"):
        result = route_audio({
            "provider": "elevenlabs",
            "contract": CONTRACT,
            "consent": True,
            "credit_check": "pass",
            "estimate_credits": credits,
        })
        assert result["status"] == "NOT_COMPUTABLE", credits
        assert result["code"] == "CREDITS_NOT_COMPUTABLE"


def test_cap_exceeded_and_bad_cap() -> None:
    over = route_audio({
        "provider": "elevenlabs",
        "contract": CONTRACT,
        "consent": True,
        "credit_check": "pass",
        "estimate_credits": 12,
        "cap_credits": 5,
    })
    assert over["code"] == "CAP_EXCEEDED"
    assert over["lifecycle"] == "NOT_COMPUTABLE"
    bad = route_audio({
        "provider": "elevenlabs",
        "contract": CONTRACT,
        "consent": True,
        "credit_check": "pass",
        "estimate_credits": 12,
        "cap_credits": "lots",
    })
    assert bad["code"] == "CAP_NOT_COMPUTABLE"


def test_approved_render_still_does_not_execute(monkeypatch) -> None:
    def explode(*_args: object, **_kwargs: object) -> None:
        raise AssertionError("network")

    monkeypatch.setattr(socket, "socket", explode)
    result = route_audio({
        "provider": "elevenlabs",
        "contract": CONTRACT,
        "consent": True,
        "credit_check": "pass",
        "estimate_credits": 12,
        "cap_credits": 12,
    })
    assert result["status"] == "PROPOSED"
    assert result["lifecycle"] == "APPROVED_FOR_RENDER"
    assert result["executes"] is False
    spend = result["spend"]
    assert isinstance(spend, dict)
    assert spend["credits"] == 12
    assert spend["live_call"] is False
    assert spend["consent"] is True
    assert _events(result) == ["VALIDATE_SPEC", "REQUEST_PRE_SPEND", "APPROVE_PAID"]


def test_unknown_provider_and_blank_shot_fail_closed() -> None:
    unknown = route_audio({"provider": "scenario", "contract": CONTRACT})
    assert unknown["code"] == "UNKNOWN_PROVIDER"
    assert unknown["lifecycle"] == "NOT_COMPUTABLE"
    blank = route_audio({"provider": "elevenlabs", "contract": {"shot_id": ""}})
    assert blank["code"] == "CONTRACT_INVALID"
    assert route_audio("elevenlabs")["code"] == "CONTRACT_INVALID"


def test_route_elevenlabs_uses_the_fixture_estimate() -> None:
    quoted = estimate(
        {"elevenlabs": {"credits_per_character": 2}},
        [{"characters": 3}],
    )
    assert isinstance(quoted, dict)
    assert quoted["total_credits"] == 6
    approved = route_elevenlabs(
        quoted, consent=True, credit_check="pass", contract=CONTRACT,
    )
    assert approved["lifecycle"] == "APPROVED_FOR_RENDER"
    spend = approved["spend"]
    assert isinstance(spend, dict)
    assert spend["credits"] == 6
    assert spend["live_call"] is False
    capped = dict(quoted)
    capped["cap_credits"] = 1
    refused = route_elevenlabs(
        capped, consent=True, credit_check="pass", contract=CONTRACT,
    )
    assert refused["code"] == "CAP_EXCEEDED"
    refused_spend = refused["spend"]
    assert isinstance(refused_spend, dict)
    assert refused_spend["credits"] is None


def test_placeholder_can_be_scored() -> None:
    routed = route_audio({"provider": "local_placeholder", "contract": CONTRACT})
    report = score_audio_take(
        {
            "shot_id": "shot-1",
            "sample_rate_hz": 48000,
        },
        {"sample_rate_hz": 48000},
        lifecycle=str(routed["lifecycle"]),
    )
    assert report["lifecycle"] == "PASSED"
    assert report["status"] == "PROPOSED"


def test_cue_sheet_without_audio_spend_is_unchanged() -> None:
    payload = cue_sheet(DOCUMENT, PLAN)
    assert payload["status"] == "PROPOSED"
    assert "audio_route" not in payload
    assert "executes" not in payload


def test_cue_sheet_refuses_a_paid_render_without_consent() -> None:
    document = dict(DOCUMENT)
    document["audio_spend"] = {
        "provider": "elevenlabs",
        "consent": False,
        "credit_check": "pass",
        "shot_id": "01",
    }
    payload = cue_sheet(document, PLAN)
    assert payload["status"] == "NOT_COMPUTABLE"
    assert payload["executes"] is False
    assert payload["code"] == "PRE_SPEND_REFUSED"
    assert "elevenlabs_estimate" not in payload
    route = payload["audio_route"]
    assert isinstance(route, dict)
    assert route["lifecycle"] == "NOT_COMPUTABLE"
    refused_spend = route["spend"]
    assert isinstance(refused_spend, dict)
    assert refused_spend["live_call"] is False


def test_cue_sheet_approval_does_not_execute() -> None:
    document = dict(DOCUMENT)
    document["audio_spend"] = {
        "provider": "elevenlabs",
        "consent": True,
        "credit_check": "pass",
        "shot_id": "01",
    }
    payload = cue_sheet(document, PLAN)
    assert payload["status"] == "PROPOSED", payload
    assert payload["executes"] is False
    route = payload["audio_route"]
    assert isinstance(route, dict)
    assert route["lifecycle"] == "APPROVED_FOR_RENDER"
    spend = route["spend"]
    assert isinstance(spend, dict)
    assert spend["live_call"] is False
    quoted = payload["elevenlabs_estimate"]
    assert isinstance(quoted, dict)
    assert spend["credits"] == quoted["total_credits"]


def test_cue_sheet_placeholder_stays_a_quote() -> None:
    document = dict(DOCUMENT)
    document["audio_spend"] = {"provider": "local_placeholder", "shot_id": "01"}
    payload = cue_sheet(document, PLAN)
    assert payload["status"] == "PROPOSED"
    assert payload["executes"] is False
    route = payload["audio_route"]
    assert isinstance(route, dict)
    assert route["lifecycle"] == "PLACEHOLDER_ONLY"
    placeholder_spend = route["spend"]
    assert isinstance(placeholder_spend, dict)
    assert placeholder_spend["credits"] == 0
