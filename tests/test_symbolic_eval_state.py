"""Every symbolic-eval transition is allowed or explicitly rejected."""

from __future__ import annotations

import pytest

from kubrick.symbolic_eval.state_machine import Event, Stage, reduce

STAGES = (
    Stage.UNVERIFIED,
    Stage.AUTOMATON_CHECK,
    Stage.EVIDENCE_STAGED,
    Stage.BLIND_READER_CHECK,
    Stage.FORGETTING_AUDIT,
    Stage.VERIFIED,
    Stage.REJECTED,
    Stage.NOT_COMPUTABLE,
)
EVENTS = (
    Event.BEGIN,
    Event.AUTOMATON_CLEAR,
    Event.AUTOMATON_VIOLATION,
    Event.AUTOMATON_INCOMPLETE,
    Event.EVIDENCE_CLEAR,
    Event.EVIDENCE_VIOLATION,
    Event.EVIDENCE_INCOMPLETE,
    Event.BLIND_RECOVERABLE,
    Event.BLIND_UNRECOVERABLE,
    Event.BLIND_INCOMPLETE,
    Event.LEDGER_CLEAR,
    Event.LEDGER_FORGOTTEN,
    Event.LEDGER_INCOMPLETE,
)
EXPECTED = {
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


def _pairs() -> list[tuple[Stage, Event]]:
    return [(state, event) for state in STAGES for event in EVENTS]


@pytest.mark.parametrize(("state", "event"), _pairs())
def test_transition_matrix(state: Stage, event: Event) -> None:
    result = reduce(state, event)
    expected = EXPECTED.get((state, event))
    assert result.event is event
    if expected is None:
        assert result.accepted is False
        assert result.state is state
        assert result.reason == "DISALLOWED_TRANSITION"
    else:
        assert result.accepted is True
        assert result.state is expected
        assert result.reason == "ACCEPTED"


def test_happy_path_is_only_the_forward_events() -> None:
    state = Stage.UNVERIFIED
    path = (
        (Event.BEGIN, Stage.AUTOMATON_CHECK),
        (Event.AUTOMATON_CLEAR, Stage.EVIDENCE_STAGED),
        (Event.EVIDENCE_CLEAR, Stage.BLIND_READER_CHECK),
        (Event.BLIND_RECOVERABLE, Stage.FORGETTING_AUDIT),
        (Event.LEDGER_CLEAR, Stage.VERIFIED),
    )
    for event, expected in path:
        result = reduce(state, event)
        assert result.accepted is True
        assert result.state is expected
        state = result.state
    assert reduce(state, Event.BEGIN).accepted is False
    assert reduce(state, Event.BEGIN).state is Stage.VERIFIED


def test_reducer_is_pure() -> None:
    first = reduce(Stage.AUTOMATON_CHECK, Event.AUTOMATON_VIOLATION)
    second = reduce(Stage.AUTOMATON_CHECK, Event.AUTOMATON_VIOLATION)
    assert first == second
    assert reduce(Stage.REJECTED, Event.LEDGER_CLEAR).state is Stage.REJECTED


def test_state_and_event_names_match_the_spec() -> None:
    assert {item.value for item in Stage} == {item.name for item in STAGES}
    assert {item.value for item in Event} == {item.name for item in EVENTS}
    assert len(EXPECTED) == 13
    assert len(_pairs()) - len(EXPECTED) == (8 * 13) - 13
