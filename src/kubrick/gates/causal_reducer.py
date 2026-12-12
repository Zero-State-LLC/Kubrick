"""Pure reducer for the causal-chain gate.

States move in one direction. PASSED, REJECTED, and NOT_COMPUTABLE are
terminal. A document that never declares causal fields does not enter this
machine: it stays UNVERIFIED outside the reducer.

PASSED is a gate result only. Callers keep authority PROPOSED. This module
does not promote anything to Continuity Forge.
"""

from __future__ import annotations

STATES = frozenset({
    "UNVERIFIED",
    "CHECKING_EDGES",
    "CHECKING_CADENCE",
    "CHECKING_GROUNDING",
    "BLIND_READ_CHECK",
    "PASSED",
    "REJECTED",
    "NOT_COMPUTABLE",
})

EVENTS = frozenset({
    "START",
    "EDGES_CLEAR",
    "EDGES_REJECT",
    "EDGES_BLOCKED",
    "CADENCE_CLEAR",
    "CADENCE_REJECT",
    "GROUNDING_CLEAR",
    "GROUNDING_REJECT",
    "GROUNDING_BLOCKED",
    "BLIND_CLEAR",
    "BLIND_REJECT",
    "BLIND_BLOCKED",
})

# (state, event) -> next state. Every other pair is disallowed.
ALLOWED: dict[tuple[str, str], str] = {
    ("UNVERIFIED", "START"): "CHECKING_EDGES",
    ("CHECKING_EDGES", "EDGES_CLEAR"): "CHECKING_CADENCE",
    ("CHECKING_EDGES", "EDGES_REJECT"): "REJECTED",
    ("CHECKING_EDGES", "EDGES_BLOCKED"): "NOT_COMPUTABLE",
    ("CHECKING_CADENCE", "CADENCE_CLEAR"): "CHECKING_GROUNDING",
    ("CHECKING_CADENCE", "CADENCE_REJECT"): "REJECTED",
    ("CHECKING_GROUNDING", "GROUNDING_CLEAR"): "BLIND_READ_CHECK",
    ("CHECKING_GROUNDING", "GROUNDING_REJECT"): "REJECTED",
    ("CHECKING_GROUNDING", "GROUNDING_BLOCKED"): "NOT_COMPUTABLE",
    ("BLIND_READ_CHECK", "BLIND_CLEAR"): "PASSED",
    ("BLIND_READ_CHECK", "BLIND_REJECT"): "REJECTED",
    ("BLIND_READ_CHECK", "BLIND_BLOCKED"): "NOT_COMPUTABLE",
}

TERMINAL = frozenset({"PASSED", "REJECTED", "NOT_COMPUTABLE"})


class DisallowedTransition(Exception):
    """The reducer was asked for a transition the table does not allow."""

    def __init__(self, state: str, event: str) -> None:
        self.state = state
        self.event = event
        super().__init__(f"disallowed causal transition: {state} + {event}")


def reduce_causal(state: str, event: str) -> str:
    """Return the next state, or raise if the pair is not in the table.

    Types are checked before the table lookup so a list or dict cannot be
    used as a mapping key.
    """
    if not isinstance(state, str) or not isinstance(event, str):
        raise DisallowedTransition("", "")
    if state not in STATES or event not in EVENTS:
        raise DisallowedTransition(state, event)
    nxt = ALLOWED.get((state, event))
    if nxt is None:
        raise DisallowedTransition(state, event)
    return nxt
