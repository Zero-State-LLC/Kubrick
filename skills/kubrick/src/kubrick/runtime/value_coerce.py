"""Shared scalar coercion helpers (replaces duplicated private copies)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence

_BLANK_TOKENS = frozenset({"", "none", "not_computable"})


def as_float(value: object) -> float | None:
    """Return float for int/float/str inputs; None for bool, other types or bad strings."""
    if isinstance(value, bool) or not isinstance(value, (int, float, str)):
        return None
    try:
        return float(value)
    except ValueError:
        return None


def as_number(value: object) -> float | None:
    """Return float for real numeric inputs only (strings and bools are rejected)."""
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    return float(value)


def is_blank(value: object) -> bool:
    """True for None or textual placeholders that carry no evidence."""
    if value is None:
        return True
    return str(value).strip().casefold() in _BLANK_TOKENS


def as_text(value: object) -> str:
    if isinstance(value, str):
        return value.strip()
    return ""


def as_mapping(value: object) -> Mapping[str, object] | None:
    if isinstance(value, Mapping):
        return value
    return None


def text_items(value: object) -> list[str]:
    if isinstance(value, str) and value.strip():
        return [value.strip()]
    if not isinstance(value, Sequence) or isinstance(value, (str, bytes)):
        return []
    return [str(item).strip() for item in value if str(item).strip()]


def unique_casefolded(items: Sequence[str]) -> list[str]:
    seen: set[str] = set()
    ordered: list[str] = []
    for item in items:
        key = item.casefold()
        if not key or key in seen:
            continue
        seen.add(key)
        ordered.append(item)
    return ordered


def string_keyed_dict(value: object) -> dict[str, object] | None:
    if not isinstance(value, dict):
        return None
    return {str(key): item for key, item in value.items()}


def mapping_or_empty(value: object) -> Mapping[str, object]:
    return value if isinstance(value, Mapping) else {}


def as_list(value: object) -> list[object]:
    if isinstance(value, Sequence) and not isinstance(value, (str, bytes)):
        return list(value)
    return []
