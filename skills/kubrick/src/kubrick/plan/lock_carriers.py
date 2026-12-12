"""Build verified lock tables for the adapter and legacy script API."""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.plan.lock_evidence import (
    _recommendation,
    carrier_for,
    carrier_rows,
    negative_only_warnings,
    positive_omitted,
)
from kubrick.plan.lock_prompt_text import compiled_prompt_text

__all__ = [
    "carrier_for",
    "lock_table",
    "negative_only_warnings",
    "positive_omitted",
    "compiled_prompt_text",
    "_recommendation",
]


def lock_table(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
) -> list[dict[str, object]]:
    """Check positive locks against rendered text, preferring adapter edits."""
    return carrier_rows(document, frames, compiled_prompt_text(document))
