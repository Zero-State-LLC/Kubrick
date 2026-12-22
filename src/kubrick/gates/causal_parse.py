"""Beat-list and causal-edge parsing for the causal-chain gate."""
from __future__ import annotations

from collections.abc import Mapping

from kubrick.gates.causal_model import (
    _ABSENT_TEXT,
    _BEAT_KEYS,
    _BOOL_FIELDS,
    _ID_KEYS,
    _LIST_KEYS,
    _MISSING,
    _MOMENTUM,
    _PROSE_KEYS,
    _REPAIR_CONFLICT,
    _REPAIR_ID,
    _REPAIR_SHAPE,
    _REPAIR_TYPE,
    _Beat,
    _blocking,
    _combine_text,
    _note_text,
    _Pair,
    _read_link,
    _read_tokens,
    _read_transition,
    _TextRead,
    _violation,
)


def _beat_records(document: Mapping[str, object]) -> tuple[str, object] | None:
    for key in _LIST_KEYS:
        if key in document:
            return key, document[key]
    return None


def _engaged(document: Mapping[str, object]) -> bool:
    if "causal_edges" in document or "cut_seams" in document:
        return True
    found = _beat_records(document)
    if found is None:
        return False
    _name, raw = found
    if not isinstance(raw, list):
        return False
    for item in raw:
        if isinstance(item, Mapping) and any(key in item for key in _BEAT_KEYS):
            return True
    return False


def _read_id(
    item: Mapping[str, object],
    index: int,
    violations: list[dict[str, str]],
) -> str | None:
    values: list[str] = []
    bad = False
    for key in _ID_KEYS:
        if key not in item:
            continue
        raw = item[key]
        field = f"beats[{index}].{key}"
        if not isinstance(raw, str):
            violations.append(_violation(
                "FIELD_TYPE_INVALID", f"{field} is not a string", _REPAIR_TYPE,
            ))
            bad = True
            continue
        text = raw.strip()
        if not text:
            violations.append(_violation("BEAT_ID_INVALID", f"{field} is empty", _REPAIR_ID))
            bad = True
            continue
        values.append(text)
    if bad:
        return None
    distinct = set(values)
    if len(distinct) > 1:
        violations.append(_violation(
            "BEAT_ID_INVALID", f"beats[{index}] ids disagree", _REPAIR_ID,
        ))
        return None
    if not values:
        violations.append(_violation(
            "BEAT_ID_INVALID", f"beats[{index}] has no id", _REPAIR_ID,
        ))
        return None
    return values[0]


def _read_prose(
    item: Mapping[str, object],
    index: int,
    violations: list[dict[str, str]],
) -> str | None:
    parts: list[str] = []
    bad = False
    for key in _PROSE_KEYS:
        if key not in item:
            continue
        raw = item[key]
        if not isinstance(raw, str):
            violations.append(_violation(
                "FIELD_TYPE_INVALID",
                f"beats[{index}].{key} is not a string",
                _REPAIR_TYPE,
            ))
            bad = True
            continue
        text = raw.strip()
        if text:
            parts.append(text)
    if bad:
        return None
    return " ".join(parts)


def _read_group(
    item: Mapping[str, object],
    index: int,
    violations: list[dict[str, str]],
) -> str | None | object:
    if "montage_group_id" not in item:
        return None
    raw = item["montage_group_id"]
    if not isinstance(raw, str):
        violations.append(_violation(
            "FIELD_TYPE_INVALID",
            f"beats[{index}].montage_group_id is not a string",
            _REPAIR_TYPE,
        ))
        return _MISSING
    text = raw.strip()
    return text or None


def _raw(item: Mapping[str, object], key: str) -> object:
    if key not in item:
        return _MISSING
    return item[key]


def _note_declared_tokens(
    item: Mapping[str, object],
    field: str,
    violations: list[dict[str, str]],
) -> bool:
    ok = True
    for key in ("produces_state", "active_goal", "consumes_state", "collides_with"):
        if key not in item:
            continue
        read = _read_tokens(item[key], f"{field}.{key}")
        if read.kind == "bad":
            violations.append(_violation("FIELD_TYPE_INVALID", read.detail, _REPAIR_TYPE))
            ok = False
    return ok


def _note_seam_types(
    value: object,
    field: str,
    violations: list[dict[str, str]],
) -> bool:
    if not isinstance(value, Mapping):
        violations.append(_violation(
            "FIELD_TYPE_INVALID", f"{field} is not an object", _REPAIR_TYPE,
        ))
        return False
    ok = True
    saw_alignment = False
    for key, item in value.items():
        if not isinstance(key, str):
            violations.append(_violation(
                "FIELD_TYPE_INVALID", f"{field} has a non-string key", _REPAIR_TYPE,
            ))
            return False
        if key in {"source", "target"}:
            continue
        if key == "momentum":
            saw_alignment = True
            if not isinstance(item, str):
                violations.append(_violation(
                    "FIELD_TYPE_INVALID", f"{field}.momentum is not a string", _REPAIR_TYPE,
                ))
                ok = False
                continue
            token = item.strip().casefold()
            if token not in _MOMENTUM:
                violations.append(_violation(
                    "FIELD_TYPE_INVALID",
                    f"{field}.momentum is not a known alignment",
                    _REPAIR_TYPE,
                ))
                ok = False
            continue
        if key in _BOOL_FIELDS:
            saw_alignment = True
            if not isinstance(item, bool):
                violations.append(_violation(
                    "FIELD_TYPE_INVALID", f"{field}.{key} is not a boolean", _REPAIR_TYPE,
                ))
                ok = False
    if not saw_alignment:
        violations.append(_violation(
            "FIELD_TYPE_INVALID", f"{field} has no alignment fields", _REPAIR_TYPE,
        ))
        return False
    return ok


def _parse_beat(
    item: object,
    index: int,
    violations: list[dict[str, str]],
) -> _Beat | None:
    if not isinstance(item, Mapping):
        violations.append(_violation(
            "FIELD_TYPE_INVALID", f"beats[{index}] is not an object", _REPAIR_SHAPE,
        ))
        return None
    label = f"beats[{index}]"
    beat_id = _read_id(item, index, violations)
    prose = _read_prose(item, index, violations)
    group = _read_group(item, index, violations)
    transition = _note_text(
        _read_transition(item["transition_type"], f"{label}.transition_type")
        if "transition_type" in item else _ABSENT_TEXT,
        violations, "", "",
    )
    link = _note_text(
        _read_link(item["causal_link"], f"{label}.causal_link")
        if "causal_link" in item else _ABSENT_TEXT,
        violations, "", "",
    )
    tokens_ok = _note_declared_tokens(item, label, violations)
    seam_ok = True
    if "cut_seam" in item:
        seam_ok = _note_seam_types(item["cut_seam"], f"{label}.cut_seam", violations)
    if (
        beat_id is None
        or prose is None
        or group is _MISSING
        or transition.kind == "bad"
        or link.kind == "bad"
        or not tokens_ok
        or not seam_ok
    ):
        return None
    return _Beat(
        index=index,
        beat_id=beat_id,
        montage_group_id=group if isinstance(group, str) else None,
        prose=prose,
        transition=transition,
        link=link,
        produces=_raw(item, "produces_state"),
        goal=_raw(item, "active_goal"),
        consumes=_raw(item, "consumes_state"),
        collides=_raw(item, "collides_with"),
        seam=_raw(item, "cut_seam"),
    )


def _text_field(owner: Mapping[str, object] | None, key: str, reader: object) -> _TextRead:
    if owner is None or key not in owner:
        return _ABSENT_TEXT
    if reader is _read_link:
        return _read_link(owner[key], f"causal_edges.{key}")
    return _read_transition(owner[key], f"causal_edges.{key}")


def _pair_for(
    source: _Beat,
    target: _Beat,
    edge: Mapping[str, object] | None,
    listed_seam: object,
    violations: list[dict[str, str]],
) -> _Pair | None:
    src, dst = source.beat_id, target.beat_id
    transition = _combine_text(
        target.transition,
        _note_text(_text_field(edge, "transition_type", _read_transition), violations, src, dst),
        "transition_type",
        violations,
        src,
        dst,
    )
    link = _combine_text(
        target.link,
        _note_text(_text_field(edge, "causal_link", _read_link), violations, src, dst),
        "causal_link",
        violations,
        src,
        dst,
    )
    if transition.kind == "bad" or link.kind == "bad":
        return None
    group = source.montage_group_id
    exempt = isinstance(group, str) and group != "" and group == target.montage_group_id
    produces = _present(source.produces, edge, "produces_state")
    goal = _present(source.goal, edge, "active_goal")
    consumes = _present(target.consumes, edge, "consumes_state")
    collides = _present(target.collides, edge, "collides_with")
    seams: list[object] = []
    if target.seam is not _MISSING:
        seams.append(target.seam)
    if edge is not None and "cut_seam" in edge:
        seams.append(edge["cut_seam"])
    if listed_seam is not _MISSING:
        seams.append(listed_seam)
    return _Pair(
        source_id=src,
        target_id=dst,
        exempt=exempt,
        transition=transition,
        link=link,
        source_prose=source.prose,
        target_prose=target.prose,
        produces=produces,
        goal=goal,
        consumes=consumes,
        collides=collides,
        seam_parts=tuple(seams),
    )


def _present(beat_raw: object, edge: Mapping[str, object] | None, key: str) -> tuple[object, ...]:
    found: list[object] = []
    if beat_raw is not _MISSING:
        found.append(beat_raw)
    if edge is not None and key in edge:
        found.append(edge[key])
    return tuple(found)


def _copy_row(item: Mapping[str, object], field: str) -> tuple[dict[str, object] | None, str]:
    copied: dict[str, object] = {}
    for key, value in item.items():
        if not isinstance(key, str):
            return None, f"{field} has a non-string key"
        copied[key] = value
    return copied, ""


def _index_rows(
    raw: object,
    label: str,
    adjacent: set[tuple[str, str]] | None,
    violations: list[dict[str, str]],
) -> dict[tuple[str, str], dict[str, object]]:
    if raw is _MISSING:
        return {}
    if not isinstance(raw, list):
        violations.append(_violation(
            "DOCUMENT_SHAPE_INVALID", f"{label} is not a list", _REPAIR_SHAPE,
        ))
        return {}
    found: dict[tuple[str, str], dict[str, object]] = {}
    for index, item in enumerate(raw):
        field = f"{label}[{index}]"
        if not isinstance(item, Mapping):
            violations.append(_violation(
                "FIELD_TYPE_INVALID", f"{field} is not an object", _REPAIR_SHAPE,
            ))
            continue
        copied, detail = _copy_row(item, field)
        if copied is None:
            violations.append(_violation("FIELD_TYPE_INVALID", detail, _REPAIR_TYPE))
            continue
        if label == "causal_edges":
            _note_declared_tokens(copied, field, violations)
            if "cut_seam" in copied:
                _note_seam_types(copied["cut_seam"], f"{field}.cut_seam", violations)
        elif label == "cut_seams":
            _note_seam_types(copied, field, violations)
        if "source" not in copied or "target" not in copied:
            violations.append(_violation(
                "FIELD_TYPE_INVALID", f"{field} needs source and target", _REPAIR_TYPE,
            ))
            continue
        source, target = copied["source"], copied["target"]
        if not isinstance(source, str) or not source.strip():
            violations.append(_violation(
                "FIELD_TYPE_INVALID", f"{field}.source is not a non-empty string", _REPAIR_TYPE,
            ))
            continue
        if not isinstance(target, str) or not target.strip():
            violations.append(_violation(
                "FIELD_TYPE_INVALID", f"{field}.target is not a non-empty string", _REPAIR_TYPE,
            ))
            continue
        key = (source.strip(), target.strip())
        if adjacent is not None and key not in adjacent:
            violations.append(_violation(
                "EDGE_CONFLICT", f"{field} is not an adjacent beat pair", _REPAIR_CONFLICT,
            ))
            continue
        if key in found:
            violations.append(_violation(
                "EDGE_CONFLICT", f"{field} repeats {key[0]}->{key[1]}", _REPAIR_CONFLICT,
            ))
            continue
        found[key] = copied
    return found


def _parse(
    document: Mapping[str, object],
    violations: list[dict[str, str]],
) -> list[_Pair]:
    picked = _beat_records(document)
    if picked is None:
        violations.append(_violation(
            "DOCUMENT_SHAPE_INVALID",
            "engaged document has no beats, shots, or frames",
            _REPAIR_SHAPE,
        ))
        return []
    name, raw = picked
    if not isinstance(raw, list):
        violations.append(_violation(
            "DOCUMENT_SHAPE_INVALID", f"{name} is not a list", _REPAIR_SHAPE,
        ))
        return []
    beats: list[_Beat] = []
    failed = False
    for index, item in enumerate(raw):
        beat = _parse_beat(item, index, violations)
        if beat is None:
            failed = True
            continue
        beats.append(beat)
    seen: dict[str, int] = {}
    for beat in beats:
        prior = seen.get(beat.beat_id)
        if prior is not None:
            violations.append(_violation(
                "DUPLICATE_BEAT_ID",
                f"beat_id {beat.beat_id} repeats at beats[{prior}] and beats[{beat.index}]",
                _REPAIR_ID,
            ))
            failed = True
        else:
            seen[beat.beat_id] = beat.index
    adjacent = {
        (beats[index].beat_id, beats[index + 1].beat_id) for index in range(len(beats) - 1)
    } if not failed else None
    edges = _index_rows(
        document["causal_edges"] if "causal_edges" in document else _MISSING,
        "causal_edges",
        adjacent,
        violations,
    )
    seams = _index_rows(
        document["cut_seams"] if "cut_seams" in document else _MISSING,
        "cut_seams",
        adjacent,
        violations,
    )
    if failed or _blocking(violations):
        return []
    pairs: list[_Pair] = []
    for index in range(len(beats) - 1):
        source, target = beats[index], beats[index + 1]
        key = (source.beat_id, target.beat_id)
        pair = _pair_for(
            source,
            target,
            edges.get(key),
            seams[key] if key in seams else _MISSING,
            violations,
        )
        if pair is None:
            failed = True
            continue
        pairs.append(pair)
    if failed or _blocking(violations):
        return []
    return pairs

