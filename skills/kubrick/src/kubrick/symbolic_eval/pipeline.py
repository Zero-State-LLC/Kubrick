"""Run the symbolic-evaluation lifecycle. Local authority stays PROPOSED."""

from __future__ import annotations

from collections.abc import Mapping

from kubrick.symbolic_eval.automaton import verify_progression
from kubrick.symbolic_eval.blind import check_blind_reader
from kubrick.symbolic_eval.common import merge_status, not_run
from kubrick.symbolic_eval.evidence import check_evidence
from kubrick.symbolic_eval.forgetting import audit_forgetting
from kubrick.symbolic_eval.state_machine import TERMINAL, Event, Stage, reduce
from kubrick.symbolic_eval.taxonomy import evaluate_taxonomy

_SCHEMA = "1.0.0"


def _advance(
    state: Stage,
    event: Event,
    transitions: list[dict[str, object]],
) -> Stage:
    result = reduce(state, event)
    if not result.accepted:
        raise RuntimeError(f"disallowed symbolic transition {state.value} {event.value}")
    transitions.append(
        {
            "from": state.value,
            "event": event.value,
            "to": result.state.value,
            "accepted": True,
        }
    )
    return result.state


def _event(kind: str, status: object) -> Event:
    name = status if isinstance(status, str) else "INCOMPLETE"
    table: dict[tuple[str, str], Event] = {
        ("automaton", "CLEAR"): Event.AUTOMATON_CLEAR,
        ("automaton", "VIOLATION"): Event.AUTOMATON_VIOLATION,
        ("automaton", "INCOMPLETE"): Event.AUTOMATON_INCOMPLETE,
        ("evidence", "CLEAR"): Event.EVIDENCE_CLEAR,
        ("evidence", "VIOLATION"): Event.EVIDENCE_VIOLATION,
        ("evidence", "INCOMPLETE"): Event.EVIDENCE_INCOMPLETE,
        ("blind", "CLEAR"): Event.BLIND_RECOVERABLE,
        ("blind", "VIOLATION"): Event.BLIND_UNRECOVERABLE,
        ("blind", "INCOMPLETE"): Event.BLIND_INCOMPLETE,
        ("ledger", "CLEAR"): Event.LEDGER_CLEAR,
        ("ledger", "VIOLATION"): Event.LEDGER_FORGOTTEN,
        ("ledger", "INCOMPLETE"): Event.LEDGER_INCOMPLETE,
    }
    return table.get((kind, name), table[(kind, "INCOMPLETE")])


def _report(
    state: Stage,
    transitions: list[dict[str, object]],
    *,
    automaton: dict[str, object],
    evidence: dict[str, object],
    blind_reader: dict[str, object],
    forgetting: dict[str, object],
    taxonomy: dict[str, object],
) -> dict[str, object]:
    return {
        "schema_version": _SCHEMA,
        "authority": "PROPOSED",
        "status": state.value,
        "state": state.value,
        "vlm_calls": 0,
        "transitions": transitions,
        "automaton": automaton,
        "evidence": evidence,
        "blind_reader": blind_reader,
        "forgetting": forgetting,
        "taxonomy": taxonomy,
    }


def evaluate(packet: object) -> dict[str, object]:
    """Evaluate one packet. `vlm_calls` is always 0."""
    state = Stage.UNVERIFIED
    transitions: list[dict[str, object]] = []
    state = _advance(state, Event.BEGIN, transitions)
    if not isinstance(packet, Mapping):
        automaton = verify_progression(None, sequence_complete=False)
        state = _advance(state, Event.AUTOMATON_INCOMPLETE, transitions)
        return _report(
            state,
            transitions,
            automaton=automaton,
            evidence=not_run(),
            blind_reader=not_run(),
            forgetting=not_run(),
            taxonomy=not_run(),
        )

    sequence_complete = packet.get("sequence_complete") is True
    automaton = verify_progression(packet.get("shots"), sequence_complete=sequence_complete)
    state = _advance(state, _event("automaton", automaton.get("status")), transitions)
    if state in TERMINAL:
        return _report(
            state,
            transitions,
            automaton=automaton,
            evidence=not_run(),
            blind_reader=not_run(),
            forgetting=not_run(),
            taxonomy=not_run(),
        )

    claims = packet.get("claims")
    evidence = check_evidence(claims)
    taxonomy = evaluate_taxonomy(packet.get("cinematography"))
    merged = merge_status(str(evidence.get("status")), str(taxonomy.get("status")))
    state = _advance(state, _event("evidence", merged), transitions)
    if state in TERMINAL:
        return _report(
            state,
            transitions,
            automaton=automaton,
            evidence=evidence,
            blind_reader=not_run(),
            forgetting=not_run(),
            taxonomy=taxonomy,
        )

    blind_reader = check_blind_reader(claims)
    state = _advance(state, _event("blind", blind_reader.get("status")), transitions)
    if state in TERMINAL:
        return _report(
            state,
            transitions,
            automaton=automaton,
            evidence=evidence,
            blind_reader=blind_reader,
            forgetting=not_run(),
            taxonomy=taxonomy,
        )

    forgetting = audit_forgetting(packet.get("ledger"))
    state = _advance(state, _event("ledger", forgetting.get("status")), transitions)
    return _report(
        state,
        transitions,
        automaton=automaton,
        evidence=evidence,
        blind_reader=blind_reader,
        forgetting=forgetting,
        taxonomy=taxonomy,
    )
