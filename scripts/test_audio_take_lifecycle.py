"""Pure audio take lifecycle. Every allowed edge, and every refusal."""
from __future__ import annotations

import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.qc.audio_take_lifecycle import (  # noqa: E402
    EVENTS,
    STATES,
    allowed_transitions,
    reduce_audio_take,
)

EXPECTED_STATES = (
    "UNSCORED",
    "SPEC_VALIDATED",
    "PRE_SPEND_CHECK",
    "APPROVED_FOR_RENDER",
    "PLACEHOLDER_ONLY",
    "QC_RUNNING",
    "PASSED",
    "FAILED",
    "NOT_COMPUTABLE",
)
EXPECTED_EVENTS = (
    "VALIDATE_SPEC",
    "REJECT_SPEC",
    "REQUEST_PRE_SPEND",
    "APPROVE_PAID",
    "SELECT_PLACEHOLDER",
    "DENY_PAID",
    "START_QC",
    "RECORD_PASS",
    "RECORD_FAIL",
    "RECORD_NOT_COMPUTABLE",
)
EXPECTED_ALLOWED = {
    ("UNSCORED", "VALIDATE_SPEC"): "SPEC_VALIDATED",
    ("UNSCORED", "REJECT_SPEC"): "NOT_COMPUTABLE",
    ("SPEC_VALIDATED", "REQUEST_PRE_SPEND"): "PRE_SPEND_CHECK",
    ("SPEC_VALIDATED", "REJECT_SPEC"): "NOT_COMPUTABLE",
    ("PRE_SPEND_CHECK", "APPROVE_PAID"): "APPROVED_FOR_RENDER",
    ("PRE_SPEND_CHECK", "SELECT_PLACEHOLDER"): "PLACEHOLDER_ONLY",
    ("PRE_SPEND_CHECK", "DENY_PAID"): "NOT_COMPUTABLE",
    ("APPROVED_FOR_RENDER", "START_QC"): "QC_RUNNING",
    ("PLACEHOLDER_ONLY", "START_QC"): "QC_RUNNING",
    ("QC_RUNNING", "RECORD_PASS"): "PASSED",
    ("QC_RUNNING", "RECORD_FAIL"): "FAILED",
    ("QC_RUNNING", "RECORD_NOT_COMPUTABLE"): "NOT_COMPUTABLE",
}
PAID_OK = {"consent": True, "credit_check": "pass", "estimate_ok": True}
DISALLOWED = [
    (state, event)
    for state in EXPECTED_STATES
    for event in EXPECTED_EVENTS
    if (state, event) not in EXPECTED_ALLOWED
]


def test_catalog_matches_the_spec() -> None:
    assert STATES == EXPECTED_STATES
    assert EVENTS == EXPECTED_EVENTS
    assert allowed_transitions() == EXPECTED_ALLOWED


@pytest.mark.parametrize(
    ("state", "event", "dest"),
    [
        pytest.param(state, event, dest, id=f"{state}-{event}")
        for (state, event), dest in EXPECTED_ALLOWED.items()
    ],
)
def test_allowed_transition(state: str, event: str, dest: str) -> None:
    context = PAID_OK if event == "APPROVE_PAID" else None
    result = reduce_audio_take(state, event, context)
    assert result["accepted"] is True
    assert result["from"] == state
    assert result["event"] == event
    assert result["state"] == dest
    assert result["code"] == "ACCEPTED"


@pytest.mark.parametrize(("state", "event"), DISALLOWED)
def test_disallowed_transition_keeps_the_state(state: str, event: str) -> None:
    result = reduce_audio_take(state, event, PAID_OK)
    assert result["accepted"] is False
    assert result["state"] == state
    assert result["from"] == state
    assert result["code"] == "DISALLOWED_TRANSITION"


@pytest.mark.parametrize(
    "context",
    [
        None,
        {},
        {"consent": "true", "credit_check": "pass", "estimate_ok": True},
        {"consent": 1, "credit_check": "pass", "estimate_ok": True},
        {"consent": "yes", "credit_check": "pass", "estimate_ok": True},
        {"consent": False, "credit_check": "pass", "estimate_ok": True},
        {"consent": True, "credit_check": "fail", "estimate_ok": True},
        {"consent": True, "credit_check": True, "estimate_ok": True},
        {"consent": True, "credit_check": "pass", "estimate_ok": False},
        {"consent": True, "credit_check": "pass"},
    ],
)
def test_paid_approval_guard_refuses_and_stays(context: dict[str, object] | None) -> None:
    result = reduce_audio_take("PRE_SPEND_CHECK", "APPROVE_PAID", context)
    assert result["accepted"] is False
    assert result["state"] == "PRE_SPEND_CHECK"
    assert result["code"] == "PRE_SPEND_REFUSED"


def test_paid_guard_does_not_unlock_a_skipped_state() -> None:
    result = reduce_audio_take("UNSCORED", "APPROVE_PAID", PAID_OK)
    assert result["accepted"] is False
    assert result["state"] == "UNSCORED"
    assert result["code"] == "DISALLOWED_TRANSITION"


def test_unknown_state_fails_closed() -> None:
    result = reduce_audio_take("BANANA", "VALIDATE_SPEC")
    assert result["accepted"] is False
    assert result["state"] == "NOT_COMPUTABLE"
    assert result["code"] == "UNKNOWN_STATE"


def test_unknown_event_stays_put() -> None:
    result = reduce_audio_take("UNSCORED", "FLY")
    assert result["accepted"] is False
    assert result["state"] == "UNSCORED"
    assert result["code"] == "UNKNOWN_EVENT"
