"""State grounding and cut-seam alignment for the causal-chain gate."""
from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.gates.causal_model import (
    _ABSENT_TOKENS,
    _BOOL_FIELDS,
    _CARRY,
    _MOMENTUM,
    _REPAIR_CONFLICT,
    _REPAIR_GROUND,
    _REPAIR_SEAM,
    _REPAIR_TYPE,
    _TURN_FIELDS,
    _Pair,
    _read_tokens,
    _TokenRead,
    _violation,
)

_SEAM_FIELDS = frozenset({"momentum", *_BOOL_FIELDS})


def _resolve_tokens(
    parts: tuple[object, ...],
    field: str,
    source: str,
    target: str,
    violations: list[dict[str, str]],
) -> _TokenRead:
    if not parts:
        return _ABSENT_TOKENS
    parsed = [_read_tokens(part, field) for part in parts]
    for item in parsed:
        if item.kind == "bad":
            violations.append(_violation(
                "FIELD_TYPE_INVALID", item.detail, _REPAIR_TYPE, source=source, target=target,
            ))
            return item
    first = parsed[0].tokens
    if any(item.tokens != first for item in parsed[1:]):
        violations.append(_violation(
            "EDGE_CONFLICT",
            f"{field} disagrees between the beat and causal_edges",
            _REPAIR_CONFLICT,
            source=source,
            target=target,
        ))
        return _TokenRead("bad", (), "")
    return parsed[0]


def _tokens_in(needle: tuple[str, ...], haystack: tuple[str, ...]) -> bool:
    allowed = set(haystack)
    for token in needle:
        if token not in allowed:
            return False
    return True


def _ground_states(pair: _Pair, violations: list[dict[str, str]]) -> None:
    src, dst = pair.source_id, pair.target_id
    produces = _resolve_tokens(pair.produces, "produces_state", src, dst, violations)
    goal = _resolve_tokens(pair.goal, "active_goal", src, dst, violations)
    consumes = _resolve_tokens(pair.consumes, "consumes_state", src, dst, violations)
    collides = _resolve_tokens(pair.collides, "collides_with", src, dst, violations)
    bad = "bad" in {produces.kind, goal.kind, consumes.kind, collides.kind}
    kind = pair.transition.value
    if bad or kind not in {"THEREFORE", "BUT"}:
        return
    if kind == "THEREFORE":
        if collides.kind == "value":
            violations.append(_violation(
                "GROUNDING_CONTRADICTION",
                "THEREFORE edge declares collides_with",
                _REPAIR_GROUND,
                source=src,
                target=dst,
            ))
        if produces.kind == "value" or consumes.kind == "value":
            if produces.kind != "value" or consumes.kind != "value":
                violations.append(_violation(
                    "GROUNDING_MISSING",
                    "THEREFORE edge is missing produces_state or consumes_state",
                    _REPAIR_GROUND,
                    source=src,
                    target=dst,
                ))
            elif not _tokens_in(consumes.tokens, produces.tokens):
                violations.append(_violation(
                    "GROUNDING_CONTRADICTION",
                    "THEREFORE consumes a state beat_i did not produce",
                    _REPAIR_GROUND,
                    source=src,
                    target=dst,
                ))
        return
    if consumes.kind == "value":
        violations.append(_violation(
            "GROUNDING_CONTRADICTION",
            "BUT edge declares consumes_state",
            _REPAIR_GROUND,
            source=src,
            target=dst,
        ))
    declared = goal.kind == "value" or produces.kind == "value" or collides.kind == "value"
    if not declared:
        return
    if collides.kind != "value" or (goal.kind != "value" and produces.kind != "value"):
        violations.append(_violation(
            "GROUNDING_MISSING",
            "BUT edge is missing collides_with or beat_i's goal or state",
            _REPAIR_GROUND,
            source=src,
            target=dst,
        ))
        return
    pool: list[str] = []
    if goal.kind == "value":
        pool.extend(goal.tokens)
    if produces.kind == "value":
        pool.extend(produces.tokens)
    if not _tokens_in(collides.tokens, tuple(pool)):
        violations.append(_violation(
            "GROUNDING_CONTRADICTION",
            "BUT collides_with is not beat_i's active goal or produced state",
            _REPAIR_GROUND,
            source=src,
            target=dst,
        ))


def _same(left: object, right: object) -> bool:
    if type(left) is not type(right):
        return False
    if isinstance(left, str) and isinstance(right, str):
        return left.strip() == right.strip()
    return left == right


def _seam_map(
    parts: tuple[object, ...],
    source: str,
    target: str,
    violations: list[dict[str, str]],
) -> dict[str, object] | None:
    merged: dict[str, object] = {}
    for index, part in enumerate(parts):
        if not isinstance(part, Mapping):
            violations.append(_violation(
                "FIELD_TYPE_INVALID",
                f"cut_seam[{index}] is not an object",
                _REPAIR_TYPE,
                source=source,
                target=target,
            ))
            return None
        for key, value in part.items():
            if not isinstance(key, str):
                violations.append(_violation(
                    "FIELD_TYPE_INVALID",
                    "cut_seam has a non-string key",
                    _REPAIR_TYPE,
                    source=source,
                    target=target,
                ))
                return None
            if key not in _SEAM_FIELDS:
                continue
            if key in merged and not _same(merged[key], value):
                violations.append(_violation(
                    "CUT_SEAM_CONTRADICTION",
                    f"cut_seam.{key} disagrees across declarations",
                    _REPAIR_SEAM,
                    source=source,
                    target=target,
                ))
                return None
            merged[key] = value
    return merged


def _seam(pair: _Pair, violations: list[dict[str, str]], *, align: bool) -> None:
    if not pair.seam_parts:
        return
    src, dst = pair.source_id, pair.target_id
    merged = _seam_map(pair.seam_parts, src, dst, violations)
    if merged is None:
        return
    problems: list[dict[str, str]] = []
    momentum: str | None = None
    if "momentum" in merged:
        raw = merged["momentum"]
        if not isinstance(raw, str):
            problems.append(_violation(
                "FIELD_TYPE_INVALID", "cut_seam.momentum is not a string", _REPAIR_TYPE,
                source=src, target=dst,
            ))
        else:
            token = raw.strip().casefold()
            if token not in _MOMENTUM:
                problems.append(_violation(
                    "FIELD_TYPE_INVALID",
                    "cut_seam.momentum is not a known alignment",
                    _REPAIR_TYPE,
                    source=src,
                    target=dst,
                ))
            else:
                momentum = token
    flags: dict[str, bool] = {}
    for key in _BOOL_FIELDS:
        if key not in merged:
            continue
        raw = merged[key]
        if not isinstance(raw, bool):
            problems.append(_violation(
                "FIELD_TYPE_INVALID",
                f"cut_seam.{key} is not a boolean",
                _REPAIR_TYPE,
                source=src,
                target=dst,
            ))
            continue
        flags[key] = raw
    if problems:
        violations.extend(problems)
        return
    if momentum is None and not flags:
        violations.append(_violation(
            "FIELD_TYPE_INVALID",
            "cut_seam has no alignment fields",
            _REPAIR_TYPE,
            source=src,
            target=dst,
        ))
        return
    carry = isinstance(momentum, str) and momentum in _CARRY
    if flags.get("consequence_carryover") is True:
        carry = True
    turn = any(flags.get(key) is True for key in _TURN_FIELDS)
    breaking = momentum == "break" or flags.get("equilibrium_break") is True or turn
    if carry and breaking:
        violations.append(_violation(
            "CUT_SEAM_CONTRADICTION",
            "cut_seam claims both carryover and an equilibrium break",
            _REPAIR_SEAM,
            source=src,
            target=dst,
        ))
        return
    if not align:
        return
    kind = pair.transition.value
    aligned = (kind == "THEREFORE" and carry) or (kind == "BUT" and breaking)
    if not aligned:
        violations.append(_violation(
            "CUT_SEAM_MISALIGN",
            f"{kind} cut does not match the seam evidence",
            _REPAIR_SEAM,
            source=src,
            target=dst,
        ))


def _ground(pairs: Sequence[_Pair]) -> list[dict[str, str]]:
    found: list[dict[str, str]] = []
    for pair in pairs:
        typed = pair.transition.value in {"THEREFORE", "BUT"}
        if not pair.exempt and typed:
            _ground_states(pair, found)
        if pair.seam_parts:
            _seam(pair, found, align=not pair.exempt and typed)
    return found

