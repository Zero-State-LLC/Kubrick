"""Role-tagged reference slots and the four-angle character sheet.

Required roles, when ``reference_slots`` is present: ``identity``,
``room_plate``, ``camera_motion``, and a sheet of ``front``, ``quarter``,
``profile``, and ``full_body`` for each named character. No network.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.gates.craft_diag import diagnostic
from kubrick.plan.storyboard import characters_of

_ROLES = frozenset({"identity", "room_plate", "camera_motion", "character_sheet"})
_SINGLES = ("identity", "room_plate", "camera_motion")
_ANGLES = frozenset({"front", "quarter", "profile", "full_body"})
_ANGLE_ALIAS = {
    "front": "front",
    "quarter": "quarter",
    "three-quarter": "quarter",
    "three_quarter": "quarter",
    "3/4": "quarter",
    "profile": "profile",
    "full_body": "full_body",
    "full-body": "full_body",
    "full body": "full_body",
}


def _role(value: object) -> str:
    if not isinstance(value, str):
        return ""
    return value.strip().casefold().replace("-", "_").replace(" ", "_")


def _angle(value: object) -> str | None:
    if not isinstance(value, str):
        return None
    return _ANGLE_ALIAS.get(value.strip().casefold())


def reference_slot_diagnostics(document: Mapping[str, object]) -> list[dict[str, object]]:
    """Blocking slot diagnostics. Empty when ``reference_slots`` is absent."""
    raw = document.get("reference_slots")
    if raw is None:
        return []
    if not isinstance(raw, Sequence) or isinstance(raw, (str, bytes)):
        return [diagnostic("REFERENCE_SLOT_ROLE", "reference_slots must be a list")]
    rows: list[dict[str, object]] = []
    counts = {role: 0 for role in _SINGLES}
    sheets: dict[str, list[str]] = {}
    for item in raw:
        if not isinstance(item, Mapping):
            rows.append(diagnostic("REFERENCE_SLOT_ROLE", "a reference slot must be an object"))
            continue
        role = _role(item.get("role"))
        if role not in _ROLES:
            rows.append(diagnostic(
                "REFERENCE_SLOT_ROLE",
                (
                    f"reference slot role {item.get('role')!r} is not identity, "
                    "room_plate, camera_motion, or character_sheet"
                ),
            ))
            continue
        if role in counts:
            counts[role] += 1
            continue
        angle = _angle(item.get("angle"))
        if angle is None:
            rows.append(diagnostic(
                "CHARACTER_SHEET_ANGLE",
                (
                    f"character sheet angle {item.get('angle')!r} is not "
                    "front, quarter, profile, or full_body"
                ),
            ))
            continue
        character = item.get("character")
        name = character.strip() if isinstance(character, str) and character.strip() else ""
        sheets.setdefault(name, []).append(angle)
    for role in _SINGLES:
        if counts[role] == 0:
            rows.append(diagnostic(
                "REFERENCE_SLOT_MISSING",
                f"reference slots are missing the {role} role",
            ))
        elif counts[role] > 1:
            rows.append(diagnostic(
                "REFERENCE_SLOT_DUPLICATE",
                f"reference slots repeat the {role} role",
            ))
    names = set(characters_of(document))
    names.update(name for name in sheets if name)
    if not names and not sheets:
        names = {""}
    for name in sorted(names):
        angles = sheets.get(name, [])
        label = name or "the subject"
        extras = [angle for angle in angles if angles.count(angle) > 1]
        if extras:
            rows.append(diagnostic(
                "CHARACTER_SHEET_DUPLICATE",
                f"character sheet for {label} repeats {sorted(set(extras))[0]}",
            ))
        missing = sorted(_ANGLES - set(angles))
        if missing:
            rows.append(diagnostic(
                "CHARACTER_SHEET_INCOMPLETE",
                f"character sheet for {label} is missing {', '.join(missing)}",
            ))
    return rows


def reference_slot_part(document: Mapping[str, object]) -> dict[str, object]:
    """Pre-render part. Engaged only when ``reference_slots`` is present."""
    if "reference_slots" not in document:
        return {"engaged": False, "diagnostics": []}
    return {"engaged": True, "diagnostics": reference_slot_diagnostics(document)}
