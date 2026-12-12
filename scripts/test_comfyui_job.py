"""Every ComfyUI render-job transition, and every refusal."""
from __future__ import annotations

import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.providers.comfyui_job import EVENTS, STATES, transition  # noqa: E402

SPEC_STATES = frozenset({
    "IDLE",
    "PREFLIGHTING",
    "QUEUED",
    "RENDERING",
    "QA_PENDING",
    "ACCEPTED",
    "REJECTED",
    "FAILED",
    "CANCELLED",
})
SPEC_EVENTS = frozenset({
    "start_preflight",
    "preflight_passed",
    "preflight_failed",
    "start_render",
    "queue_failed",
    "render_completed",
    "render_failed",
    "qa_accepted",
    "qa_rejected",
    "qa_failed",
    "cancel",
})
EXPECTED: list[tuple[str, str, str]] = [
    ("IDLE", "start_preflight", "PREFLIGHTING"),
    ("IDLE", "cancel", "CANCELLED"),
    ("PREFLIGHTING", "preflight_passed", "QUEUED"),
    ("PREFLIGHTING", "preflight_failed", "FAILED"),
    ("PREFLIGHTING", "cancel", "CANCELLED"),
    ("QUEUED", "start_render", "RENDERING"),
    ("QUEUED", "queue_failed", "FAILED"),
    ("QUEUED", "cancel", "CANCELLED"),
    ("RENDERING", "render_completed", "QA_PENDING"),
    ("RENDERING", "render_failed", "FAILED"),
    ("RENDERING", "cancel", "CANCELLED"),
    ("QA_PENDING", "qa_accepted", "ACCEPTED"),
    ("QA_PENDING", "qa_rejected", "REJECTED"),
    ("QA_PENDING", "qa_failed", "FAILED"),
    ("QA_PENDING", "cancel", "CANCELLED"),
]
ALLOWED = {(state, event) for state, event, _nxt in EXPECTED}
DISALLOWED: list[tuple[str, str]] = [
    (state, event)
    for state in sorted(SPEC_STATES)
    for event in sorted(SPEC_EVENTS)
    if (state, event) not in ALLOWED
]


def test_vocabulary_matches_the_spec() -> None:
    assert STATES == SPEC_STATES
    assert EVENTS == SPEC_EVENTS
    assert len(EXPECTED) == 15
    assert len(DISALLOWED) == len(SPEC_STATES) * len(SPEC_EVENTS) - len(EXPECTED)
    sources = {state for state, _event, _nxt in EXPECTED}
    assert sources.isdisjoint({"ACCEPTED", "REJECTED", "FAILED", "CANCELLED"})


@pytest.mark.parametrize(
    ("state", "event", "expected"),
    EXPECTED,
    ids=[f"{state}-{event}" for state, event, _nxt in EXPECTED],
)
def test_allowed_transition(state: str, event: str, expected: str) -> None:
    result = transition(state, event)
    assert result == {
        "from": state,
        "event": event,
        "state": expected,
        "allowed": True,
        "code": "OK",
    }


@pytest.mark.parametrize(
    ("state", "event"),
    DISALLOWED,
    ids=[f"{state}-refuses-{event}" for state, event in DISALLOWED],
)
def test_disallowed_transition_keeps_the_state(state: str, event: str) -> None:
    result = transition(state, event)
    assert result == {
        "from": state,
        "event": event,
        "state": state,
        "allowed": False,
        "code": "DISALLOWED_TRANSITION",
    }


def test_unknown_state_is_rejected() -> None:
    result = transition("MELTED", "cancel")
    assert result["allowed"] is False
    assert result["code"] == "UNKNOWN_STATE"
    assert result["state"] == "MELTED"


def test_unknown_event_is_rejected() -> None:
    result = transition("IDLE", "skip_to_accepted")
    assert result["allowed"] is False
    assert result["code"] == "UNKNOWN_EVENT"
    assert result["state"] == "IDLE"


def test_non_string_inputs_are_unknown() -> None:
    result = transition(None, "cancel")
    assert result["code"] == "UNKNOWN_STATE"
    assert result["state"] is None
    known = transition("QUEUED", None)
    assert known["code"] == "UNKNOWN_EVENT"
    assert known["state"] == "QUEUED"
