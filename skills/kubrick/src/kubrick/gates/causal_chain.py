"""Opt-in THEREFORE / BUT causal-chain gate.

A storyboard that does not declare causal fields is left UNVERIFIED and is
not a failure. When any causal field is present, adjacent beats need a
THEREFORE or BUT connector unless they share a montage group. Local results
stay PROPOSED. This module does not edit the symbolic or anti-slop auditors.
"""

from __future__ import annotations

import argparse
import json
from collections.abc import Mapping, Sequence

from kubrick.gates.causal_blind_reader import classify_causal_read
from kubrick.gates.causal_ground import _ground
from kubrick.gates.causal_model import (
    _REPAIR_BLIND,
    _REPAIR_GAP,
    _REPAIR_SHAPE,
    _REPAIR_TYPE,
    _blocking,
    _Pair,
    _violation,
)
from kubrick.gates.causal_parse import _engaged, _parse
from kubrick.gates.causal_reducer import reduce_causal
from kubrick.runtime.io_safety import load_structured, write_text_bounded

_SCHEMA = "1.0.0"


def _edge_gaps(pairs: Sequence[_Pair]) -> list[dict[str, str]]:
    found: list[dict[str, str]] = []
    for pair in pairs:
        if pair.exempt:
            continue
        transition = pair.transition
        if transition.kind != "value":
            found.append(_violation(
                "CAUSAL_GAP",
                transition.detail or "transition_type is missing",
                _REPAIR_GAP,
                source=pair.source_id,
                target=pair.target_id,
            ))
        elif transition.value == "AND_THEN":
            found.append(_violation(
                "CAUSAL_GAP",
                "transition_type is AND_THEN",
                _REPAIR_GAP,
                source=pair.source_id,
                target=pair.target_id,
            ))
        link = pair.link
        if link.kind != "value":
            found.append(_violation(
                "CAUSAL_GAP",
                link.detail or "causal_link is missing",
                _REPAIR_GAP,
                source=pair.source_id,
                target=pair.target_id,
            ))
    return found


def _cadence(pairs: Sequence[_Pair]) -> list[dict[str, str]]:
    found: list[dict[str, str]] = []
    run: list[_Pair] = []

    def flush() -> None:
        if len(run) < 3:
            return
        kind = run[0].transition.value
        if kind not in {"THEREFORE", "BUT"}:
            return
        code = "CADENCE_FLAT" if kind == "THEREFORE" else "CADENCE_WHIPLASH"
        repair = (
            "Break the run with a BUT edge so consequence is not the only connector."
            if kind == "THEREFORE"
            else "Break the run with a THEREFORE edge so reversals follow a cause."
        )
        labels = ", ".join(f"{item.source_id}->{item.target_id}" for item in run)
        found.append(_violation(
            code,
            f"{len(run)} consecutive {kind} edges ({labels})",
            repair,
            source=run[0].source_id,
            target=run[-1].target_id,
        ))

    for pair in pairs:
        if pair.exempt:
            continue
        if run and pair.transition.value == run[0].transition.value:
            run.append(pair)
            continue
        flush()
        run = [pair]
    flush()
    return found


def _blind(pairs: Sequence[_Pair]) -> list[dict[str, str]]:
    found: list[dict[str, str]] = []
    for pair in pairs:
        if pair.exempt or pair.transition.value not in {"THEREFORE", "BUT"}:
            continue
        if not isinstance(pair.link.value, str):
            found.append(_violation(
                "FIELD_TYPE_INVALID",
                "causal_link is not a string",
                _REPAIR_TYPE,
                source=pair.source_id,
                target=pair.target_id,
            ))
            continue
        read = classify_causal_read(pair.source_prose, pair.target_prose, pair.link.value)
        if read == "AND_THEN":
            code, repair = "WEAK_CAUSAL_READ", _REPAIR_BLIND
        elif read != pair.transition.value:
            code, repair = "BLIND_TYPE_MISMATCH", _REPAIR_BLIND
        else:
            continue
        found.append(_violation(
            code,
            f"authored {pair.transition.value} blind-reads as {read}",
            repair,
            source=pair.source_id,
            target=pair.target_id,
        ))
    return found


def _run(events: Sequence[str]) -> tuple[str, list[str]]:
    state = "UNVERIFIED"
    trace = [state]
    for event in events:
        state = reduce_causal(state, event)
        trace.append(state)
    return state, trace


def _result(
    state: str,
    engaged: bool,
    violations: list[dict[str, str]],
    trace: list[str],
    pairs: Sequence[_Pair],
) -> dict[str, object]:
    exempt = sum(1 for pair in pairs if pair.exempt)
    return {
        "schema_version": _SCHEMA,
        "gate": "causal_chain",
        "state": state,
        "authority": "PROPOSED",
        "engaged": engaged,
        "violations": violations,
        "trace": trace,
        "edge_count": len(pairs) - exempt,
        "exempt_count": exempt,
    }


def _finish(
    events: list[str],
    violations: list[dict[str, str]],
    pairs: list[_Pair],
) -> dict[str, object]:
    state, trace = _run(events)
    return _result(state, True, violations, trace, pairs)


def evaluate(document: object) -> dict[str, object]:
    """Run the causal-chain lifecycle. Unmarked plans stay UNVERIFIED."""
    if not isinstance(document, Mapping):
        state, trace = _run(["START", "EDGES_BLOCKED"])
        return _result(
            state,
            True,
            [_violation("DOCUMENT_SHAPE_INVALID", "document is not an object", _REPAIR_SHAPE)],
            trace,
            [],
        )
    if not _engaged(document):
        return _result("UNVERIFIED", False, [], ["UNVERIFIED"], [])
    violations: list[dict[str, str]] = []
    pairs = _parse(document, violations)
    events = ["START"]
    if _blocking(violations):
        events.append("EDGES_BLOCKED")
        return _finish(events, violations, [])
    gaps = _edge_gaps(pairs)
    if gaps:
        events.append("EDGES_REJECT")
        return _finish(events, [*violations, *gaps], pairs)
    events.append("EDGES_CLEAR")
    cadence = _cadence(pairs)
    if cadence:
        events.append("CADENCE_REJECT")
        return _finish(events, [*violations, *cadence], pairs)
    events.append("CADENCE_CLEAR")
    grounding = _ground(pairs)
    if _blocking(grounding):
        events.append("GROUNDING_BLOCKED")
        return _finish(events, [*violations, *grounding], pairs)
    if grounding:
        events.append("GROUNDING_REJECT")
        return _finish(events, [*violations, *grounding], pairs)
    events.append("GROUNDING_CLEAR")
    blind = _blind(pairs)
    if _blocking(blind):
        events.append("BLIND_BLOCKED")
    elif blind:
        events.append("BLIND_REJECT")
    else:
        events.append("BLIND_CLEAR")
    return _finish(events, [*violations, *blind], pairs)


def _load(path: str) -> tuple[object | None, str]:
    try:
        loaded: object = load_structured(path)
    except SystemExit:
        raise
    except Exception as exc:
        return None, str(exc)
    return loaded, ""


def main(argv: list[str] | None = None) -> int:
    """Read a plan and print the causal-chain verdict."""
    parser = argparse.ArgumentParser(description="Opt-in THEREFORE/BUT causal-chain gate.")
    parser.add_argument("--input", required=True)
    parser.add_argument("--output")
    args = parser.parse_args(argv)
    loaded, error = _load(args.input)
    if error or loaded is None:
        result = evaluate(None)
        rows = result["violations"]
        if isinstance(rows, list) and rows and isinstance(rows[0], dict):
            rows[0]["evidence"] = error or "document is not readable"
    else:
        result = evaluate(loaded)
    rendered = json.dumps(result, indent=2)
    print(rendered)
    if args.output:
        write_text_bounded(args.output, rendered + "\n")
    state = result["state"]
    if state == "REJECTED":
        return 1
    if state == "NOT_COMPUTABLE":
        return 4
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
