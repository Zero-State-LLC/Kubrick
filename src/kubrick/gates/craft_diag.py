"""Shared diagnostic rows for the video craft checks.

The rows are plain dicts so callers can attach them to a PROPOSED or
NOT_COMPUTABLE payload without a new schema package.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence


def diagnostic(
    code: str,
    message: str,
    *,
    shot: str | None = None,
    blocking: bool = True,
) -> dict[str, object]:
    """One structured finding. ``blocking`` refuses spend when the check is engaged."""
    return {"code": code, "message": message, "shot": shot, "blocking": blocking}


def combine(parts: Sequence[Mapping[str, object]]) -> dict[str, object]:
    """Fold checker parts into one pre-render report.

    A part is ``{engaged, diagnostics}``. Nothing engaged is ``SKIP`` and
    does not change a caller payload. Any blocking row is ``NOT_COMPUTABLE``.
    """
    diagnostics: list[dict[str, object]] = []
    engaged = False
    for part in parts:
        if part.get("engaged") is True:
            engaged = True
        raw = part.get("diagnostics")
        if isinstance(raw, Sequence) and not isinstance(raw, (str, bytes)):
            for row in raw:
                if isinstance(row, dict):
                    diagnostics.append(row)
    if not engaged:
        return {
            "status": "SKIP",
            "blocks_spend": False,
            "code": None,
            "message": "",
            "diagnostics": [],
        }
    blocking = [row for row in diagnostics if row.get("blocking") is True]
    if not blocking:
        return {
            "status": "PASS",
            "blocks_spend": False,
            "code": None,
            "message": "",
            "diagnostics": diagnostics,
        }
    first = blocking[0]
    return {
        "status": "NOT_COMPUTABLE",
        "blocks_spend": True,
        "code": first.get("code"),
        "message": first.get("message"),
        "diagnostics": diagnostics,
    }
