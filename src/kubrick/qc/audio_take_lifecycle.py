"""Pure audio take lifecycle.

Callers send events. This module is the only table of legal moves.
A refused event leaves a known state where it was.
"""
from __future__ import annotations

from collections.abc import Mapping

STATES = (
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
EVENTS = (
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

_STATES = frozenset(STATES)
_EVENTS = frozenset(EVENTS)
_TRANSITIONS: dict[tuple[str, str], str] = {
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


def allowed_transitions() -> dict[tuple[str, str], str]:
    """A copy of the allowed edges. Mutating the copy does not change the reducer."""
    return dict(_TRANSITIONS)


def _paid_guard(context: Mapping[str, object] | None) -> bool:
    if not isinstance(context, Mapping):
        return False
    return (
        context.get("consent") is True
        and context.get("credit_check") == "pass"
        and context.get("estimate_ok") is True
    )


def reduce_audio_take(
    state: object,
    event: object,
    context: Mapping[str, object] | None = None,
) -> dict[str, object]:
    """Apply one event. Disallowed events do not move a known state."""
    state_text = state if isinstance(state, str) else ""
    event_text = event if isinstance(event, str) else ""
    if state_text not in _STATES:
        return {
            "from": state_text or state,
            "event": event_text or event,
            "state": "NOT_COMPUTABLE",
            "accepted": False,
            "code": "UNKNOWN_STATE",
        }
    if event_text not in _EVENTS:
        return {
            "from": state_text,
            "event": event_text or event,
            "state": state_text,
            "accepted": False,
            "code": "UNKNOWN_EVENT",
        }
    destination = _TRANSITIONS.get((state_text, event_text))
    if destination is None:
        return {
            "from": state_text,
            "event": event_text,
            "state": state_text,
            "accepted": False,
            "code": "DISALLOWED_TRANSITION",
        }
    if event_text == "APPROVE_PAID" and not _paid_guard(context):
        return {
            "from": state_text,
            "event": event_text,
            "state": state_text,
            "accepted": False,
            "code": "PRE_SPEND_REFUSED",
        }
    return {
        "from": state_text,
        "event": event_text,
        "state": destination,
        "accepted": True,
        "code": "ACCEPTED",
    }
