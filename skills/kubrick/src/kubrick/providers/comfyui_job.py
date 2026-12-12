"""Pure ComfyUI render-job lifecycle.

The reducer records one event at a time. It does not probe an endpoint, write
a file, or submit a prompt. A disallowed pair leaves the state unchanged.
"""
from __future__ import annotations

from typing import Any

IDLE = "IDLE"
PREFLIGHTING = "PREFLIGHTING"
QUEUED = "QUEUED"
RENDERING = "RENDERING"
QA_PENDING = "QA_PENDING"
ACCEPTED = "ACCEPTED"
REJECTED = "REJECTED"
FAILED = "FAILED"
CANCELLED = "CANCELLED"

START_PREFLIGHT = "start_preflight"
PREFLIGHT_PASSED = "preflight_passed"
PREFLIGHT_FAILED = "preflight_failed"
START_RENDER = "start_render"
QUEUE_FAILED = "queue_failed"
RENDER_COMPLETED = "render_completed"
RENDER_FAILED = "render_failed"
QA_ACCEPTED = "qa_accepted"
QA_REJECTED = "qa_rejected"
QA_FAILED = "qa_failed"
CANCEL = "cancel"

STATES = frozenset({
    IDLE,
    PREFLIGHTING,
    QUEUED,
    RENDERING,
    QA_PENDING,
    ACCEPTED,
    REJECTED,
    FAILED,
    CANCELLED,
})
EVENTS = frozenset({
    START_PREFLIGHT,
    PREFLIGHT_PASSED,
    PREFLIGHT_FAILED,
    START_RENDER,
    QUEUE_FAILED,
    RENDER_COMPLETED,
    RENDER_FAILED,
    QA_ACCEPTED,
    QA_REJECTED,
    QA_FAILED,
    CANCEL,
})
TERMINAL_STATES = frozenset({ACCEPTED, REJECTED, FAILED, CANCELLED})

# (state, event) -> next state. Every other pair is rejected.
TRANSITIONS: dict[tuple[str, str], str] = {
    (IDLE, START_PREFLIGHT): PREFLIGHTING,
    (IDLE, CANCEL): CANCELLED,
    (PREFLIGHTING, PREFLIGHT_PASSED): QUEUED,
    (PREFLIGHTING, PREFLIGHT_FAILED): FAILED,
    (PREFLIGHTING, CANCEL): CANCELLED,
    (QUEUED, START_RENDER): RENDERING,
    (QUEUED, QUEUE_FAILED): FAILED,
    (QUEUED, CANCEL): CANCELLED,
    (RENDERING, RENDER_COMPLETED): QA_PENDING,
    (RENDERING, RENDER_FAILED): FAILED,
    (RENDERING, CANCEL): CANCELLED,
    (QA_PENDING, QA_ACCEPTED): ACCEPTED,
    (QA_PENDING, QA_REJECTED): REJECTED,
    (QA_PENDING, QA_FAILED): FAILED,
    (QA_PENDING, CANCEL): CANCELLED,
}


def transition(state: object, event: object) -> dict[str, Any]:
    """Apply one event. Unknown or disallowed pairs do not move the state."""
    if not isinstance(state, str) or state not in STATES:
        return _rejected(state, event, "UNKNOWN_STATE")
    if not isinstance(event, str) or event not in EVENTS:
        return _rejected(state, event, "UNKNOWN_EVENT")
    nxt = TRANSITIONS.get((state, event))
    if nxt is None:
        return _rejected(state, event, "DISALLOWED_TRANSITION")
    return {
        "from": state,
        "event": event,
        "state": nxt,
        "allowed": True,
        "code": "OK",
    }


def _rejected(state: object, event: object, code: str) -> dict[str, Any]:
    return {
        "from": state,
        "event": event,
        "state": state,
        "allowed": False,
        "code": code,
    }
