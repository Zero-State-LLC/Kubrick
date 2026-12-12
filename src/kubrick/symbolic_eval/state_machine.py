"""Pure reducer for the symbolic-evaluation lifecycle."""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum


class Stage(Enum):
    UNVERIFIED = "UNVERIFIED"
    AUTOMATON_CHECK = "AUTOMATON_CHECK"
    EVIDENCE_STAGED = "EVIDENCE_STAGED"
    BLIND_READER_CHECK = "BLIND_READER_CHECK"
    FORGETTING_AUDIT = "FORGETTING_AUDIT"
    VERIFIED = "VERIFIED"
    REJECTED = "REJECTED"
    NOT_COMPUTABLE = "NOT_COMPUTABLE"


class Event(Enum):
    BEGIN = "BEGIN"
    AUTOMATON_CLEAR = "AUTOMATON_CLEAR"
    AUTOMATON_VIOLATION = "AUTOMATON_VIOLATION"
    AUTOMATON_INCOMPLETE = "AUTOMATON_INCOMPLETE"
    EVIDENCE_CLEAR = "EVIDENCE_CLEAR"
    EVIDENCE_VIOLATION = "EVIDENCE_VIOLATION"
    EVIDENCE_INCOMPLETE = "EVIDENCE_INCOMPLETE"
    BLIND_RECOVERABLE = "BLIND_RECOVERABLE"
    BLIND_UNRECOVERABLE = "BLIND_UNRECOVERABLE"
    BLIND_INCOMPLETE = "BLIND_INCOMPLETE"
    LEDGER_CLEAR = "LEDGER_CLEAR"
    LEDGER_FORGOTTEN = "LEDGER_FORGOTTEN"
    LEDGER_INCOMPLETE = "LEDGER_INCOMPLETE"


ALLOWED: dict[tuple[Stage, Event], Stage] = {
    (Stage.UNVERIFIED, Event.BEGIN): Stage.AUTOMATON_CHECK,
    (Stage.AUTOMATON_CHECK, Event.AUTOMATON_CLEAR): Stage.EVIDENCE_STAGED,
    (Stage.AUTOMATON_CHECK, Event.AUTOMATON_VIOLATION): Stage.REJECTED,
    (Stage.AUTOMATON_CHECK, Event.AUTOMATON_INCOMPLETE): Stage.NOT_COMPUTABLE,
    (Stage.EVIDENCE_STAGED, Event.EVIDENCE_CLEAR): Stage.BLIND_READER_CHECK,
    (Stage.EVIDENCE_STAGED, Event.EVIDENCE_VIOLATION): Stage.REJECTED,
    (Stage.EVIDENCE_STAGED, Event.EVIDENCE_INCOMPLETE): Stage.NOT_COMPUTABLE,
    (Stage.BLIND_READER_CHECK, Event.BLIND_RECOVERABLE): Stage.FORGETTING_AUDIT,
    (Stage.BLIND_READER_CHECK, Event.BLIND_UNRECOVERABLE): Stage.REJECTED,
    (Stage.BLIND_READER_CHECK, Event.BLIND_INCOMPLETE): Stage.NOT_COMPUTABLE,
    (Stage.FORGETTING_AUDIT, Event.LEDGER_CLEAR): Stage.VERIFIED,
    (Stage.FORGETTING_AUDIT, Event.LEDGER_FORGOTTEN): Stage.REJECTED,
    (Stage.FORGETTING_AUDIT, Event.LEDGER_INCOMPLETE): Stage.NOT_COMPUTABLE,
}

TERMINAL = frozenset({Stage.VERIFIED, Stage.REJECTED, Stage.NOT_COMPUTABLE})


@dataclass(frozen=True)
class Transition:
    state: Stage
    event: Event
    accepted: bool
    reason: str


def reduce(state: Stage, event: Event) -> Transition:
    """Return the next state, or the same state when the pair is not allowed."""
    destination = ALLOWED.get((state, event))
    if destination is None:
        return Transition(state, event, False, "DISALLOWED_TRANSITION")
    return Transition(destination, event, True, "ACCEPTED")
