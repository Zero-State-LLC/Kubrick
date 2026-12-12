"""Cast ownership, visibility and reference matching shared by prompts and evidence."""
from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.plan.brief_constraints import string_list
from kubrick.plan.continuity_locks import wardrobe_lines
from kubrick.plan.storyboard import characters_of, frame_field, screen_mode


def normalized_lock(text: str) -> str:
    return " ".join(text.casefold().split())


def _owners(document: Mapping[str, object]) -> dict[str, set[str]]:
    owned: dict[str, set[str]] = {}
    for name, spec in characters_of(document).items():
        for lock in string_list(spec.get("character_locks")):
            owned.setdefault(normalized_lock(lock), set()).add(name)
    return owned


def _kept_locks(
    document: Mapping[str, object],
    cleaned: Sequence[str],
    present: Sequence[str],
) -> list[str]:
    owned = _owners(document)
    kept: list[str] = []
    for lock in cleaned:
        owners = owned.get(normalized_lock(lock), set())
        if not owners or owners & set(present):
            kept.append(lock)
    return kept


def frame_locks(
    document: Mapping[str, object],
    frame: Mapping[str, object],
    locks: Sequence[object],
) -> list[str]:
    """Identity locks for this frame.

    ``cast: []`` drops them. ``characters: []`` does not, because an absent
    cast list is the only explicit empty frame.
    """
    mode, present = screen_mode(frame)
    cleaned = [str(item).strip() for item in locks if str(item).strip()]
    if mode != "cast":
        if mode == "characters" and present:
            return _kept_locks(document, cleaned, present)
        return cleaned
    if not present:
        return []
    return _kept_locks(document, cleaned, present)


def _ref_ids(ref: Mapping[str, object]) -> set[str]:
    found: set[str] = set()
    for key in ("path", "mediaObjectId"):
        value = ref.get(key)
        if isinstance(value, str) and value.strip():
            found.add(value.strip())
    return found


def reference_attached(
    frame: Mapping[str, object],
    ref: Mapping[str, object],
    owner: str,
) -> bool:
    """Listed on the frame, or implicit when the frame names no references."""
    images = frame_field(frame, "reference_images")
    if isinstance(images, Sequence) and not isinstance(images, (str, bytes)):
        names = {str(item).strip() for item in images if str(item).strip()}
        if names:
            return bool(_ref_ids(ref) & names)
    _mode, present = screen_mode(frame)
    return owner in present


def declares_feature(declares: Sequence[str], feature: str) -> bool:
    folded = feature.casefold().strip()
    for item in declares:
        words = item.casefold().replace("-", " ").split()
        if folded == item.casefold().strip() or folded in words:
            return True
    return False


def wardrobe_lines_for(document: Mapping[str, object], frame: Mapping[str, object]) -> list[str]:
    mode, present = screen_mode(frame)
    if mode == "cast" and not present:
        return []
    if mode != "cast":
        return wardrobe_lines(document, frame)
    limited = dict(frame)
    limited["characters"] = present
    return wardrobe_lines(document, limited)
