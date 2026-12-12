"""Spoken word budget. Twelve words per ten seconds unless the contract sets a rate.

Action text counts only when ``word_budget`` is present, so an ordinary action
prompt does not engage the gate. No network.
"""

from __future__ import annotations

import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field

from kubrick.gates.craft_diag import diagnostic
from kubrick.plan.storyboard import frame_field, frame_id, shot_labels

DEFAULT_WORDS_PER_10S = 12.0
_WORD = re.compile(r"[A-Za-z0-9']+")
_SPEAKER = re.compile(r"^[A-Za-z0-9_ ]{1,40}:\s*")
_SPOKEN_KEYS = ("dialogue", "speech", "speech_lines", "spoken")


def _lines(value: object) -> list[str]:
    if isinstance(value, str):
        return [value]
    if isinstance(value, Sequence) and not isinstance(value, (str, bytes)):
        found: list[str] = []
        for item in value:
            if isinstance(item, str):
                found.append(item)
            elif isinstance(item, Mapping):
                text = item.get("line") or item.get("text")
                if isinstance(text, str):
                    found.append(text)
        return found
    return []


def _count(lines: Sequence[str]) -> int:
    total = 0
    for line in lines:
        body = _SPEAKER.sub("", line.strip())
        total += len(_WORD.findall(body))
    return total


def _duration(frame: Mapping[str, object]) -> float | None:
    for key in ("duration_seconds", "durationSeconds", "duration"):
        raw = frame_field(frame, key)
        if isinstance(raw, bool) or not isinstance(raw, (int, float)):
            continue
        if float(raw) <= 0:
            return None
        return float(raw)
    return None


@dataclass
class _Clip:
    words: int = 0
    duration: float = 0.0
    missing: bool = False
    shots: list[str] = field(default_factory=list)
    paid: bool = False


def _selected(frame: Mapping[str, object], index: int, selected: set[str] | None) -> bool:
    if selected is None:
        return True
    return bool(shot_labels(frame, index) & selected)


def budget_part(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None = None,
) -> dict[str, object]:
    """Per-clip spoken budget. A clip is one ``clip_id`` or one shot."""
    contract = document.get("word_budget")
    has_contract = isinstance(contract, Mapping)
    spoken_present = any(
        _lines(frame_field(frame, key)) for frame in frames for key in _SPOKEN_KEYS
    )
    if not has_contract and not spoken_present:
        return {"engaged": False, "diagnostics": []}
    rate = DEFAULT_WORDS_PER_10S
    if isinstance(contract, Mapping):
        raw_rate = contract.get("words_per_10s")
        if raw_rate is not None:
            bad_rate = (
                isinstance(raw_rate, bool)
                or not isinstance(raw_rate, (int, float))
                or float(raw_rate) <= 0
            )
            if bad_rate:
                return {"engaged": True, "diagnostics": [diagnostic(
                    "WORD_BUDGET_RATE_INVALID",
                    "word_budget.words_per_10s must be a positive number",
                )]}
            rate = float(raw_rate)
    groups: dict[str, _Clip] = {}
    order: list[str] = []
    for index, frame in enumerate(frames, start=1):
        clip = frame_field(frame, "clip_id")
        key = clip.strip() if isinstance(clip, str) and clip.strip() else frame_id(frame, index)
        bucket = groups.get(key)
        if bucket is None:
            bucket = _Clip()
            groups[key] = bucket
            order.append(key)
        shot = frame_id(frame, index)
        bucket.shots.append(shot)
        if _selected(frame, index, selected):
            bucket.paid = True
        spoken: list[str] = []
        for spoken_key in _SPOKEN_KEYS:
            spoken.extend(_lines(frame_field(frame, spoken_key)))
        words = _count(spoken)
        if has_contract:
            action = frame_field(frame, "action")
            if isinstance(action, str):
                words += _count([action])
            elif isinstance(action, Mapping):
                words += _count([
                    str(action.get(name) or "")
                    for name in ("verb", "path_or_change", "subject")
                ])
        bucket.words += words
        duration = _duration(frame)
        if words > 0 and duration is None:
            bucket.missing = True
        elif duration is not None:
            bucket.duration += duration
    rows: list[dict[str, object]] = []
    for key in order:
        bucket = groups[key]
        if not bucket.paid:
            continue
        shot = bucket.shots[0] if bucket.shots else key
        words = bucket.words
        if words == 0 and not has_contract:
            continue
        if bucket.missing or bucket.duration <= 0:
            rows.append(diagnostic(
                "WORD_BUDGET_DURATION_MISSING",
                f"clip {key} has spoken text and no positive duration",
                shot=shot,
            ))
            continue
        allowed = rate * bucket.duration / 10.0
        if words > allowed + 1e-9:
            rows.append(diagnostic(
                "WORD_BUDGET_EXCEEDED",
                (
                    f"clip {key} has {words} words; the budget is {allowed:.2f} "
                    f"({rate:g} words per 10 seconds)"
                ),
                shot=shot,
            ))
    return {"engaged": True, "diagnostics": rows}
