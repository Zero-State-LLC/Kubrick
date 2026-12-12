"""Contact-sheet room lock, per-shot pins, and prop identity.

One room and one lighting state per contact sheet. Each listed shot pins
focal length, camera height, and geographic light direction. A prop keeps its
identity until a shot names a visible state-changing action. No network.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.gates.craft_diag import diagnostic
from kubrick.plan.storyboard import frame_id, shot_labels

_CARDINALS = frozenset({
    "n", "e", "s", "w",
    "north", "east", "south", "west",
    "northeast", "northwest", "southeast", "southwest",
    "north-east", "north-west", "south-east", "south-west",
})


def _selected(frame: Mapping[str, object], index: int, selected: set[str] | None) -> bool:
    if selected is None:
        return True
    return bool(shot_labels(frame, index) & selected)


def _index(frames: Sequence[Mapping[str, object]]) -> dict[str, tuple[int, Mapping[str, object]]]:
    found: dict[str, tuple[int, Mapping[str, object]]] = {}
    for index, frame in enumerate(frames, start=1):
        for label in shot_labels(frame, index):
            found.setdefault(label, (index, frame))
    return found


def _positive(value: object) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) and float(value) > 0


def _light(value: object) -> bool:
    if isinstance(value, str) and value.strip().casefold() in _CARDINALS:
        return True
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return False
    return 0.0 <= float(value) <= 360.0


def _sheet_rows(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None,
) -> list[dict[str, object]]:
    raw = document.get("contact_sheets")
    if not isinstance(raw, Sequence) or isinstance(raw, (str, bytes)):
        return []
    located = _index(frames)
    rows: list[dict[str, object]] = []
    for sheet in raw:
        if not isinstance(sheet, Mapping):
            rows.append(diagnostic("ROOM_LOCK_MISSING", "a contact sheet must be an object"))
            continue
        sheet_id = str(sheet.get("id") or "contact-sheet")
        shots = sheet.get("shots")
        if isinstance(shots, Sequence) and not isinstance(shots, (str, bytes)):
            names = [str(item) for item in shots]
        else:
            names = []
        if not names:
            rows.append(diagnostic(
                "ROOM_LOCK_MISSING",
                f"contact sheet {sheet_id} lists no shots",
                shot=sheet_id,
            ))
            continue
        room = sheet.get("room_id")
        light = sheet.get("lighting_state")
        room_ok = isinstance(room, str) and bool(room.strip())
        light_ok = isinstance(light, str) and bool(light.strip())
        if not room_ok or not light_ok:
            rows.append(diagnostic(
                "ROOM_LOCK_MISSING",
                f"contact sheet {sheet_id} needs one room_id and one lighting_state",
                shot=sheet_id,
            ))
            continue
        for name in names:
            found = located.get(name)
            if found is None:
                rows.append(diagnostic(
                    "ROOM_LOCK_MISSING",
                    f"contact sheet {sheet_id} names missing shot {name}",
                    shot=name,
                ))
                continue
            index, frame = found
            if not _selected(frame, index, selected):
                continue
            if frame.get("room_id") != room:
                rows.append(diagnostic(
                    "ROOM_LOCK_BROKEN",
                    f"shot {name} leaves the locked room {room!r} on sheet {sheet_id}",
                    shot=name,
                ))
            if frame.get("lighting_state") != light:
                rows.append(diagnostic(
                    "LIGHTING_LOCK_BROKEN",
                    f"shot {name} leaves the locked lighting {light!r} on sheet {sheet_id}",
                    shot=name,
                ))
            pins = (
                ("focal_length_mm", _positive(frame.get("focal_length_mm"))),
                ("camera_height_m", _positive(frame.get("camera_height_m"))),
                ("light_direction", _light(frame.get("light_direction"))),
            )
            missing = [label for label, ok in pins if not ok]
            if missing:
                rows.append(diagnostic(
                    "PIN_MISSING",
                    f"shot {name} is missing pinned {', '.join(missing)}",
                    shot=name,
                ))
    return rows


def _actions(frame: Mapping[str, object]) -> dict[str, Mapping[str, object]]:
    raw = frame.get("prop_actions")
    found: dict[str, Mapping[str, object]] = {}
    if not isinstance(raw, Sequence) or isinstance(raw, (str, bytes)):
        return found
    for item in raw:
        if isinstance(item, Mapping) and isinstance(item.get("id"), str):
            found[item["id"]] = item
    return found


def _prop_rows(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None,
) -> list[dict[str, object]]:
    raw = document.get("prop_invariants")
    declared: Sequence[object] | None
    if isinstance(raw, Sequence) and not isinstance(raw, (str, bytes)):
        declared = raw
    else:
        declared = None
    per_shot = any(isinstance(frame.get("prop_identity"), Mapping) for frame in frames)
    if declared is None and not per_shot:
        return []
    current: dict[str, str] = {}
    if declared is not None:
        for item in declared:
            prop_id = item.get("id") if isinstance(item, Mapping) else None
            identity = item.get("identity") if isinstance(item, Mapping) else None
            if isinstance(prop_id, str) and isinstance(identity, str):
                current[prop_id] = identity
    rows: list[dict[str, object]] = []
    for index, frame in enumerate(frames, start=1):
        identity = frame.get("prop_identity")
        if not isinstance(identity, Mapping):
            continue
        actions = _actions(frame)
        shot = frame_id(frame, index)
        pay = _selected(frame, index, selected)
        for prop_id, value in identity.items():
            name = str(prop_id)
            if not isinstance(value, str) or not value.strip():
                if pay:
                    rows.append(diagnostic(
                        "PROP_IDENTITY_BROKEN",
                        f"shot {shot} prop {name} has no identity",
                        shot=shot,
                    ))
                continue
            previous = current.get(name)
            action = actions.get(name)
            changed = previous is not None and previous != value
            allowed = isinstance(action, Mapping) and action.get("state_change") is True
            if changed and not allowed and pay:
                rows.append(diagnostic(
                    "PROP_IDENTITY_BROKEN",
                    (
                        f"shot {shot} changes prop {name} from {previous!r} to {value!r} "
                        "without a visible state-changing action"
                    ),
                    shot=shot,
                ))
            if previous is None or not changed or allowed:
                current[name] = value
    return rows


def scene_lock_diagnostics(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None = None,
) -> list[dict[str, object]]:
    """Blocking room, pin, and prop diagnostics. Empty when those fields are absent."""
    return [
        *_sheet_rows(document, frames, selected),
        *_prop_rows(document, frames, selected),
    ]


def scene_lock_part(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None = None,
) -> dict[str, object]:
    """Pre-render part. Engaged when a contact sheet or a prop identity is present."""
    sheets = document.get("contact_sheets")
    props = document.get("prop_invariants")
    per_shot = any(isinstance(frame.get("prop_identity"), Mapping) for frame in frames)
    engaged = (
        isinstance(sheets, Sequence) and not isinstance(sheets, (str, bytes))
    ) or (
        isinstance(props, Sequence) and not isinstance(props, (str, bytes))
    ) or per_shot
    if not engaged:
        return {"engaged": False, "diagnostics": []}
    return {"engaged": True, "diagnostics": scene_lock_diagnostics(document, frames, selected)}
