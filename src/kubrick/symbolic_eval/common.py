"""Shared parsing for the symbolic-interpretation evaluator.

Reports stay local. Nothing here calls a visual model.
"""

from __future__ import annotations

import re

from kubrick.runtime.value_coerce import as_text as text_of

_CLOCK = re.compile(r"^(?:(\d+):)?(\d{1,2}):(\d{2})(?:\.(\d{1,3}))?$")
_WORD = re.compile(r"[a-z0-9]+")
_NEGATION = re.compile(r"\b(?:no|not|without|absent|missing|never)\s+([a-z0-9]+)")
STOPWORDS = frozenset(
    {
        "a",
        "an",
        "the",
        "of",
        "and",
        "or",
        "to",
        "in",
        "on",
        "at",
        "for",
        "with",
        "from",
        "by",
        "as",
        "is",
        "are",
        "was",
        "were",
        "be",
        "been",
        "this",
        "that",
        "it",
        "its",
        "into",
        "over",
        "under",
        "while",
        "than",
        "then",
        "their",
        "his",
        "her",
        "she",
        "he",
        "they",
        "them",
        "no",
        "not",
        "never",
        "without",
    }
)


def timestamp_ms(value: object) -> int | None:
    """Return milliseconds, or None when the timestamp cannot be ordered."""
    if isinstance(value, bool) or value is None:
        return None
    if isinstance(value, (int, float)):
        if value < 0:
            return None
        return int(round(float(value) * 1000))
    text = text_of(value)
    if not text:
        return None
    if re.fullmatch(r"\d+(?:\.\d+)?", text):
        return int(round(float(text) * 1000))
    match = _CLOCK.fullmatch(text)
    if match is None:
        return None
    hours = int(match.group(1) or 0)
    minutes = int(match.group(2))
    seconds = int(match.group(3))
    if minutes > 59 or seconds > 59:
        return None
    fraction = (match.group(4) or "0").ljust(3, "0")
    return ((hours * 60 + minutes) * 60 + seconds) * 1000 + int(fraction)


def content_tokens(text: str) -> list[str]:
    return [
        word
        for word in _WORD.findall(text.lower())
        if word not in STOPWORDS and len(word) > 1
    ]


def token_bag(text: str) -> set[str]:
    return set(content_tokens(text))


def token_supported(token: str, bag: set[str]) -> bool:
    if token in bag:
        return True
    if len(token) < 4:
        return False
    return any(
        len(other) >= 4 and (other.startswith(token) or token.startswith(other))
        for other in bag
    )


def negated_words(text: str) -> set[str]:
    return {match.group(1) for match in _NEGATION.finditer(text.lower())}


def contradicted(token: str, negated: set[str]) -> bool:
    return any(
        token_supported(token, {word}) or token_supported(word, {token}) for word in negated
    )


def shares(text: str, bag: set[str]) -> bool:
    return any(token_supported(token, bag) for token in content_tokens(text))


def violation(
    code: str,
    *,
    shot_id: str = "",
    timestamp: str = "",
    track_id: str = "",
    formula: str = "",
    detail: str = "",
) -> dict[str, str]:
    return {
        "code": code,
        "shot_id": shot_id,
        "timestamp": timestamp,
        "track_id": track_id,
        "formula": formula,
        "detail": detail,
    }


def sort_rows(rows: list[dict[str, str]]) -> list[dict[str, str]]:
    return sorted(
        rows,
        key=lambda row: (
            row["track_id"],
            row["timestamp"],
            row["shot_id"],
            row["code"],
            row["detail"],
        ),
    )


def merge_status(*statuses: str) -> str:
    rank = {"CLEAR": 0, "INCOMPLETE": 1, "VIOLATION": 2}
    chosen = "CLEAR"
    for status in statuses:
        normalized = status if status in rank else "INCOMPLETE"
        if rank[normalized] > rank[chosen]:
            chosen = normalized
    return chosen


def section(
    status: str,
    violations: list[dict[str, str]],
    gaps: list[dict[str, str]],
    **extra: object,
) -> dict[str, object]:
    body: dict[str, object] = {
        "status": status,
        "violations": sort_rows(violations),
        "gaps": sort_rows(gaps),
        "vlm_calls": 0,
    }
    body.update(extra)
    return body


def status_of(violations: list[dict[str, str]], gaps: list[dict[str, str]]) -> str:
    if violations:
        return "VIOLATION"
    if gaps:
        return "INCOMPLETE"
    return "CLEAR"


def not_run() -> dict[str, object]:
    return {"status": "NOT_RUN", "violations": [], "gaps": [], "vlm_calls": 0}
