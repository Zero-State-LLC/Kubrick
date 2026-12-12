"""Field readers and records for the causal-chain gate.

Types are checked before any set or dict membership.
"""
from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

_SCHEMA = "1.0.0"
_LIST_KEYS = ("beats", "shots", "frames")
_ID_KEYS = ("beat_id", "shot_id", "frame_id", "id")
_PROSE_KEYS = ("text", "description", "action", "summary")
_BEAT_KEYS = frozenset({
    "transition_type",
    "causal_link",
    "montage_group_id",
    "produces_state",
    "active_goal",
    "collides_with",
    "consumes_state",
    "cut_seam",
})
_BLOCKING = frozenset({
    "DOCUMENT_SHAPE_INVALID",
    "FIELD_TYPE_INVALID",
    "DUPLICATE_BEAT_ID",
    "BEAT_ID_INVALID",
    "EDGE_CONFLICT",
    "CUT_SEAM_CONTRADICTION",
})
_MOMENTUM = frozenset({"carryover", "consequence", "break", "none"})
_CARRY = frozenset({"carryover", "consequence"})
_BOOL_FIELDS = (
    "consequence_carryover",
    "equilibrium_break",
    "framing_turn",
    "eyeline_turn",
    "audio_cue_turn",
)
_TURN_FIELDS = ("framing_turn", "eyeline_turn", "audio_cue_turn")
_REPAIR_TYPE = "Declare the field with the type required by the causal-chain spec."
_REPAIR_GAP = "Use THEREFORE or BUT and a non-empty causal_link. AND_THEN is not a cause."
_REPAIR_ID = "Give every beat one distinct non-empty string id."
_REPAIR_CONFLICT = "Make each declared copy of the connector identical."
_REPAIR_GROUND = "Point THEREFORE at a produced state, or BUT at the active goal or state."
_REPAIR_SEAM = "THEREFORE needs momentum carryover. BUT needs an equilibrium break."
_REPAIR_BLIND = "Rewrite the link so it still reads as a cause or a collision without the label."
_REPAIR_SHAPE = "Provide a list of beat objects when the causal gate is engaged."
_MISSING = object()


def _violation(
    code: str,
    evidence: str,
    repair: str,
    *,
    source: str = "",
    target: str = "",
) -> dict[str, str]:
    return {
        "code": code,
        "source": source,
        "target": target,
        "evidence": evidence,
        "repair": repair,
    }


def _blocking(violations: Sequence[Mapping[str, str]]) -> bool:
    for item in violations:
        code = item.get("code")
        if isinstance(code, str) and code in _BLOCKING:
            return True
    return False


@dataclass(frozen=True)
class _TextRead:
    kind: str
    value: str
    detail: str


_ABSENT_TEXT = _TextRead("absent", "", "")


@dataclass(frozen=True)
class _TokenRead:
    kind: str
    tokens: tuple[str, ...]
    detail: str


_ABSENT_TOKENS = _TokenRead("absent", (), "")


@dataclass(frozen=True)
class _Beat:
    index: int
    beat_id: str
    montage_group_id: str | None
    prose: str
    transition: _TextRead
    link: _TextRead
    produces: object
    goal: object
    consumes: object
    collides: object
    seam: object


@dataclass(frozen=True)
class _Pair:
    source_id: str
    target_id: str
    exempt: bool
    transition: _TextRead
    link: _TextRead
    source_prose: str
    target_prose: str
    produces: tuple[object, ...]
    goal: tuple[object, ...]
    consumes: tuple[object, ...]
    collides: tuple[object, ...]
    seam_parts: tuple[object, ...]


def _canonical(value: str) -> str | None:
    token = "_".join(value.strip().casefold().replace("-", " ").split())
    if token == "therefore":
        return "THEREFORE"
    if token == "but":
        return "BUT"
    if token in {"and_then", "andthen"}:
        return "AND_THEN"
    return None


def _read_transition(value: object, field: str) -> _TextRead:
    if not isinstance(value, str):
        return _TextRead("bad", "", f"{field} is not a string")
    if not value.strip():
        return _TextRead("gap", "", f"{field} is empty")
    canonical = _canonical(value)
    if canonical is None:
        return _TextRead("bad", "", f"{field} is not a known connector")
    return _TextRead("value", canonical, "")


def _read_link(value: object, field: str) -> _TextRead:
    if not isinstance(value, str):
        return _TextRead("bad", "", f"{field} is not a string")
    text = value.strip()
    if not text:
        return _TextRead("gap", "", f"{field} is empty")
    return _TextRead("value", text, "")


def _read_tokens(value: object, field: str) -> _TokenRead:
    if isinstance(value, str):
        text = value.strip()
        if not text:
            return _TokenRead("bad", (), f"{field} is empty")
        return _TokenRead("value", (text,), "")
    if isinstance(value, Sequence) and not isinstance(value, (str, bytes)):
        tokens: list[str] = []
        for index, item in enumerate(value):
            if not isinstance(item, str) or not item.strip():
                return _TokenRead("bad", (), f"{field}[{index}] is not a non-empty string")
            tokens.append(item.strip())
        if not tokens:
            return _TokenRead("bad", (), f"{field} is empty")
        return _TokenRead("value", tuple(tokens), "")
    return _TokenRead("bad", (), f"{field} is not a string or list of strings")


def _note_text(
    read: _TextRead,
    violations: list[dict[str, str]],
    source: str,
    target: str,
) -> _TextRead:
    if read.kind == "bad":
        violations.append(_violation(
            "FIELD_TYPE_INVALID", read.detail, _REPAIR_TYPE, source=source, target=target,
        ))
    return read


def _combine_text(
    left: _TextRead,
    right: _TextRead,
    field: str,
    violations: list[dict[str, str]],
    source: str,
    target: str,
) -> _TextRead:
    if left.kind == "bad" or right.kind == "bad":
        return _TextRead("bad", "", "")
    if left.kind == "value" and right.kind == "value" and left.value != right.value:
        violations.append(_violation(
            "EDGE_CONFLICT",
            f"{field} disagrees between the beat and causal_edges",
            _REPAIR_CONFLICT,
            source=source,
            target=target,
        ))
        return _TextRead("bad", "", "")
    if left.kind == "value" and right.kind == "gap":
        violations.append(_violation(
            "EDGE_CONFLICT",
            f"{field} is set on one side and empty on the other",
            _REPAIR_CONFLICT,
            source=source,
            target=target,
        ))
        return _TextRead("bad", "", "")
    if left.kind == "gap" and right.kind == "value":
        violations.append(_violation(
            "EDGE_CONFLICT",
            f"{field} is set on one side and empty on the other",
            _REPAIR_CONFLICT,
            source=source,
            target=target,
        ))
        return _TextRead("bad", "", "")
    if left.kind == "value":
        return left
    if right.kind == "value":
        return right
    if left.kind == "gap":
        return left
    if right.kind == "gap":
        return right
    return _TextRead("gap", "", f"{field} is missing")

