"""Hint-free local classification of a beat pair.

The reader never receives ``transition_type``. A causal_link that is only
the label word (THEREFORE, BUT, AND_THEN) does not count as evidence.
Prose with no consequence marker and no adversative marker reads as
AND_THEN.
"""

from __future__ import annotations

import re

_CONSEQUENCE: tuple[str, ...] = (
    "as a result",
    "caused by",
    "leads to",
    "resulting in",
    "which causes",
    "which forces",
    "so that",
    "consequently",
    "because",
    "therefore",
    "hence",
    "thus",
    "so",
)
_ADVERSATIVE: tuple[str, ...] = (
    "even though",
    "nevertheless",
    "unexpectedly",
    "although",
    "however",
    "despite",
    "instead",
    "whereas",
    "though",
    "yet",
    "but",
)
_PHRASES: tuple[tuple[str, str], ...] = tuple(
    sorted(
        tuple((phrase, "THEREFORE") for phrase in _CONSEQUENCE)
        + tuple((phrase, "BUT") for phrase in _ADVERSATIVE),
        key=lambda item: len(item[0]),
        reverse=True,
    )
)
_SO_SKIP = frozenset({"far", "much", "many", "long"})
_STOP = frozenset({
    "a", "an", "the", "of", "to", "and", "or", "in", "on", "at",
    "is", "be", "as", "by", "that", "this",
    "then", "andthen", "therefore", "but",
})
_WORD = re.compile(r"[A-Za-z0-9]+")


def _bounded(text: str, start: int, end: int) -> bool:
    before = start == 0 or not text[start - 1].isalnum()
    after = end == len(text) or not text[end].isalnum()
    return before and after


def _so_skipped(text: str, end: int) -> bool:
    rest = text[end:]
    index = 0
    while index < len(rest) and rest[index].isspace():
        index += 1
    word: list[str] = []
    while index < len(rest) and rest[index].isalpha():
        word.append(rest[index])
        index += 1
    return "".join(word) in _SO_SKIP


def _fold_index(text: str) -> tuple[str, list[int]]:
    """Case-fold ``text`` and map each folded index back to the original."""
    parts: list[str] = []
    origin: list[int] = []
    for index, char in enumerate(text):
        piece = char.casefold()
        parts.append(piece)
        origin.extend(index for _ in piece)
    return "".join(parts), origin


def _find_markers(text: str) -> list[tuple[int, int, str]]:
    """Marker spans as (start, end, THEREFORE|BUT) on ``text`` indexes."""
    if not isinstance(text, str) or not text:
        return []
    folded, origin = _fold_index(text)
    occupied = [False] * len(text)
    found: list[tuple[int, int, str]] = []
    for phrase, kind in _PHRASES:
        needle = phrase.casefold()
        start = 0
        while True:
            index = folded.find(needle, start)
            if index < 0:
                break
            end = index + len(needle)
            start = index + 1
            if not _bounded(folded, index, end):
                continue
            left = origin[index]
            right = origin[end - 1] + 1
            if any(occupied[left:right]):
                continue
            if phrase == "so" and _so_skipped(folded, end):
                continue
            for cursor in range(left, right):
                occupied[cursor] = True
            found.append((left, right, kind))
    return found


def _has_content(text: str, spans: list[tuple[int, int, str]]) -> bool:
    for match in _WORD.finditer(text):
        start, end = match.start(), match.end()
        if any(start >= left and end <= right for left, right, _kind in spans):
            continue
        if match.group(0).casefold() in _STOP:
            continue
        return True
    return False


def _usable_markers(text: str, *, require_content: bool) -> list[tuple[int, int, str]]:
    if not isinstance(text, str):
        return []
    found = _find_markers(text)
    if require_content and found and not _has_content(text, found):
        return []
    return found


def classify_causal_read(source_text: str, target_text: str, causal_link: str) -> str:
    """Classify a pair as THEREFORE, BUT, or AND_THEN.

    Reading order is the source beat, then the causal link, then the target
    beat. When both families appear, the later marker wins. The link's own
    markers count only when the link also names an event, so a pasted label
    is not a cause.
    """
    if not isinstance(source_text, str) or not isinstance(target_text, str):
        raise TypeError("beat prose must be a string")
    if not isinstance(causal_link, str):
        raise TypeError("causal_link must be a string")
    ranked: list[tuple[int, int, str]] = []
    for section, text, link in (
        (0, source_text, False),
        (1, causal_link, True),
        (2, target_text, False),
    ):
        for start, _end, kind in _usable_markers(text, require_content=link):
            ranked.append((section, start, kind))
    if not ranked:
        return "AND_THEN"
    _section, _start, kind = max(ranked, key=lambda item: (item[0], item[1]))
    return kind
