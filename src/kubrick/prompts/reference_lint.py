#!/usr/bin/env python3
"""Reference scope, location locks, counts, and cast. Issues #33 and #34.

``scope`` without ``applies_to`` is author metadata. A reference is scoped only
when ``applies_to`` names exactly one id who is on screen. ``cast`` is read
only when the frame has that key. ``characters: []`` alone does not drop
identity lines.
"""
from __future__ import annotations

import re
from collections.abc import Mapping, Sequence

from kubrick.gates.hold_scope import frame_view, view_clauses
from kubrick.plan.brief_constraints import negative_form, string_list
from kubrick.plan.continuity_locks import normalized_lock
from kubrick.plan.reference_scope import declares_feature as declares_feature
from kubrick.plan.reference_scope import frame_locks as frame_locks
from kubrick.plan.reference_scope import reference_attached as reference_attached
from kubrick.plan.reference_scope import wardrobe_lines_for as wardrobe_lines_for
from kubrick.plan.storyboard import characters_of, frame_field, frame_id, reference_id, warning
from kubrick.plan.storyboard import screen_mode as screen_mode
from kubrick.prompts.prompt_text import positive_prompt

_COUNT_WORDS = (
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
)
_WORD_INDEX = {word: index for index, word in enumerate(_COUNT_WORDS)}
_NO_LOCK = re.compile(r"^(?:no|without)\s+(?:a\s+|an\s+|the\s+)?(.+)$", re.IGNORECASE)
_COUNT_X = re.compile(r"^(.+?)\s+x\s*(\d+)$", re.IGNORECASE)
_COUNT_LEAD = re.compile(
    r"^(\d+|zero|one|two|three|four|five|six|seven|eight|nine|ten)\s+(.+)$",
    re.IGNORECASE,
)
_BLEED = (
    "scope the reference with applies_to naming one on-screen character, "
    "or drop it from this frame"
)
_LOCATION = "edit the location reference, drop the lock, or accept the drift"


def _form(text: str) -> str:
    formed = negative_form(text)
    return normalized_lock(formed if formed is not None else text)


def identity_inputs(
    document: Mapping[str, object],
    frame: Mapping[str, object],
    locks: Sequence[object],
    negatives: Sequence[object],
) -> tuple[list[str], list[str]]:
    """Locks and negatives after the cast filter. Absent cast keeps both."""
    kept = frame_locks(document, frame, locks)
    mode, _present = screen_mode(frame)
    if mode == "absent":
        return kept, [str(item) for item in negatives]
    kept_forms = {_form(item) for item in kept}
    all_forms = {_form(str(item)) for item in locks}
    filtered: list[str] = []
    for item in negatives:
        text = str(item)
        if _form(text) in all_forms and _form(text) not in kept_forms:
            continue
        filtered.append(text)
    return kept, filtered


def bound_positive(
    source: str,
    extras: Sequence[object],
    negatives: Sequence[object],
    locks: Sequence[object],
    document: Mapping[str, object],
    frame: Mapping[str, object],
) -> str:
    kept_locks, kept_negatives = identity_inputs(document, frame, locks, negatives)
    return positive_prompt(source, extras, kept_negatives, kept_locks)


def count_phrase(name: str, count: int) -> str:
    word = _COUNT_WORDS[count] if 0 <= count <= 10 else str(count)
    label = name if count == 1 or name.endswith("s") else f"{name}s"
    return f"exactly {word} {label}"


def _int_map(value: object) -> dict[str, int]:
    if not isinstance(value, Mapping):
        return {}
    found: dict[str, int] = {}
    for key, raw in value.items():
        if isinstance(raw, bool) or not isinstance(raw, int):
            continue
        found[str(key)] = raw
    return found


def merged_counts(document: Mapping[str, object], frame: Mapping[str, object]) -> dict[str, int]:
    counts = _int_map(document.get("counts"))
    counts.update(_int_map(frame_field(frame, "counts")))
    return counts


def _count_lines(document: Mapping[str, object], frame: Mapping[str, object]) -> list[str]:
    return [count_phrase(name, count) for name, count in merged_counts(document, frame).items()]


def _character_refs(spec: Mapping[str, object]) -> list[Mapping[str, object]]:
    raw = spec.get("references")
    if not isinstance(raw, Sequence) or isinstance(raw, (str, bytes)):
        return []
    refs: list[Mapping[str, object]] = []
    for ref in raw:
        if not isinstance(ref, Mapping):
            continue
        role = str(ref.get("role") or "character").strip().casefold()
        if role == "character":
            refs.append(ref)
    return refs


def _scoped_to_one(ref: Mapping[str, object], present: Sequence[str]) -> str | None:
    applies = string_list(ref.get("applies_to"))
    if len(applies) == 1 and applies[0] in present:
        return applies[0]
    return None


def _other_text(others: Sequence[str]) -> str:
    if not others:
        return "anyone else"
    return " or ".join(f"the {name}" for name in others)


def _binding_lines(document: Mapping[str, object], frame: Mapping[str, object]) -> list[str]:
    _mode, present = screen_mode(frame)
    lines: list[str] = []
    for owner, spec in characters_of(document).items():
        for ref in _character_refs(spec):
            if not reference_attached(frame, ref, owner):
                continue
            target = _scoped_to_one(ref, present)
            if target is None:
                continue
            others = [name for name in present if name != target]
            lines.append(
                f"reference {reference_id(ref)} defines {target} only; ignore its background; "
                f"it does not apply to {_other_text(others)}"
            )
    return lines


def _bleed_one(
    frame: Mapping[str, object],
    shot: str,
    owner: str,
    ref: Mapping[str, object],
    present: Sequence[str],
) -> dict[str, str | None] | None:
    if len(present) < 2 or not reference_attached(frame, ref, owner):
        return None
    if _scoped_to_one(ref, present) is not None:
        return None
    names = ", ".join(present)
    return warning(
        "REFERENCE_BLEED_RISK",
        shot,
        f"frame {shot} reference {reference_id(ref)} can bleed onto {names}",
        _BLEED,
    )


def bleed_warnings(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
) -> list[dict[str, str | None]]:
    found: list[dict[str, str | None]] = []
    for index, frame in enumerate(frames, start=1):
        _mode, present = screen_mode(frame)
        shot = frame_id(frame, index)
        for owner, spec in characters_of(document).items():
            for ref in _character_refs(spec):
                item = _bleed_one(frame, shot, owner, ref, present)
                if item is not None:
                    found.append(item)
    return found


def _count_declare(text: str) -> tuple[str, int] | None:
    match = _COUNT_X.match(text.strip())
    if match is not None:
        return match.group(1).strip(), int(match.group(2))
    lead = _COUNT_LEAD.match(text.strip())
    if lead is None:
        return None
    raw_count = lead.group(1).casefold()
    count = _WORD_INDEX[raw_count] if raw_count in _WORD_INDEX else int(raw_count)
    return lead.group(2).strip(), count


def _count_key(name: str, counts: Mapping[str, int]) -> str | None:
    folded = {key.casefold(): key for key in counts}
    token = name.casefold()
    if token in folded:
        return folded[token]
    if token.endswith("s") and token[:-1] in folded:
        return folded[token[:-1]]
    return None


def _location_refs(location: Mapping[str, object]) -> list[Mapping[str, object]]:
    raw = location.get("references")
    if not isinstance(raw, Sequence) or isinstance(raw, (str, bytes)):
        return []
    return [item for item in raw if isinstance(item, Mapping)]


def _feature_hit(declare: str, locks: Sequence[str]) -> str | None:
    for lock in locks:
        match = _NO_LOCK.match(lock.strip())
        if match is not None and normalized_lock(match.group(1)) == normalized_lock(declare):
            return lock
    return None


def _contradiction(
    ident: str,
    declare: str,
    locks: Sequence[str],
    counts: Mapping[str, int],
) -> dict[str, str | None] | None:
    parsed = _count_declare(declare)
    if parsed is not None:
        folded_key = _count_key(parsed[0], counts)
        if folded_key is not None and counts[folded_key] != parsed[1]:
            return warning(
                "LOCATION_REFERENCE_CONTRADICTION",
                None,
                (
                    f"location reference {ident} declares '{declare}' "
                    f"against counts {folded_key}: {counts[folded_key]}"
                ),
                _LOCATION,
            )
        if folded_key is not None:
            return None
    hit = _feature_hit(declare, locks)
    if hit is None:
        return None
    return warning(
        "LOCATION_REFERENCE_CONTRADICTION",
        None,
        f"location reference {ident} declares '{declare}' against lock '{hit}'",
        _LOCATION,
    )


def location_warnings(document: Mapping[str, object]) -> list[dict[str, str | None]]:
    location = document.get("location")
    if not isinstance(location, Mapping):
        return []
    locks = string_list(location.get("locks"))
    counts = _int_map(document.get("counts"))
    found: list[dict[str, str | None]] = []
    for ref in _location_refs(location):
        ident = reference_id(ref)
        for declare in string_list(ref.get("declares")):
            item = _contradiction(ident, declare, locks, counts)
            if item is not None:
                found.append(item)
    return found


def prompt_lines(
    document: Mapping[str, object],
    frame: Mapping[str, object],
    prop_lines: Sequence[str],
) -> list[str]:
    """Lock lines prepended to one frame. Empty cast drops wardrobe.

    A POV frame does not take wardrobe or asymmetry lines.
    """
    mode, present = screen_mode(frame)
    pov = frame_view(frame) == "pov"
    lines: list[str] = []
    if mode == "cast" and not present:
        lines.append("nobody is in frame")
    elif not pov:
        lines.extend(wardrobe_lines_for(document, frame))
    lines.extend(prop_lines)
    lines.extend(_count_lines(document, frame))
    lines.extend(_binding_lines(document, frame))
    if not pov:
        from kubrick.prompts.audio_screen_locks import asymmetry_lines

        lines.extend(asymmetry_lines(document, frame))
    lines.extend(view_clauses(document, frame))
    from kubrick.plan.lock_positive_lines import lock_negative_lines, lock_positive_lines

    lines.extend(lock_positive_lines(document, frame))
    lines.extend(lock_negative_lines(document, frame))
    return lines


def extra_warnings(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
    provider: str,
) -> list[dict[str, str | None]]:
    """Bleed, location, start-frame, and negative-only warnings."""
    from kubrick.gates.start_frame_gate import start_warnings
    from kubrick.plan.lock_evidence import negative_only_warnings

    return [
        *bleed_warnings(document, frames),
        *location_warnings(document),
        *start_warnings(frames, provider),
        *negative_only_warnings(document, frames, provider),
    ]
