"""Two-frame cut-seam contract.

The pair is the last trimmed frame of shot N and the first trimmed frame of
shot N+1. Five invariants are yes/no fixture answers. A missing answer is
NOT_COMPUTABLE. This module does not open images or call a model.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

INVARIANTS = (
    "screen_sides",
    "active_props",
    "spawned_objects",
    "wardrobe",
    "shadow_color_temperature",
)
_YES = frozenset({"yes", "true", "y"})
_NO = frozenset({"no", "false", "n"})


def _answer(value: object) -> bool | None:
    if isinstance(value, bool):
        return value
    if isinstance(value, str) and value.strip().casefold() in _YES:
        return True
    if isinstance(value, str) and value.strip().casefold() in _NO:
        return False
    return None


def _one(row: Mapping[str, object], index: int) -> dict[str, object]:
    left = row.get("left_shot") or row.get("shot_n")
    right = row.get("right_shot") or row.get("shot_n1")
    left_s = left.strip() if isinstance(left, str) and left.strip() else ""
    right_s = right.strip() if isinstance(right, str) and right.strip() else ""
    pair = [left_s or f"seam-{index}-left", right_s or f"seam-{index}-right"]
    label = f"last trimmed frame of shot {pair[0]} | first trimmed frame of shot {pair[1]}"
    answers: dict[str, object] = {}
    failures: list[str] = []
    if not left_s or not right_s:
        failures.append("CUT_SEAM_INCOMPLETE")
    for name in INVARIANTS:
        parsed = _answer(row.get(name))
        answers[name] = parsed
        if parsed is None:
            failures.append("CUT_SEAM_INCOMPLETE")
        elif parsed is False:
            failures.append(f"CUT_SEAM_{name.upper()}")
    status = "PASS" if not failures else "NOT_COMPUTABLE"
    code = failures[0] if failures else None
    return {
        "pair": pair,
        "frames": label,
        "invariants": answers,
        "status": status,
        "code": code,
        "codes": failures,
    }


def seam_report(document: Mapping[str, object]) -> dict[str, object]:
    """Evaluate ``cut_seams``. Absent key is ``SKIP``. Any no or gap fails closed."""
    if "cut_seams" not in document:
        return {
            "status": "SKIP",
            "code": None,
            "message": "",
            "pairs": [],
        }
    raw = document.get("cut_seams")
    if not isinstance(raw, Sequence) or isinstance(raw, (str, bytes)) or not raw:
        return {
            "status": "NOT_COMPUTABLE",
            "code": "CUT_SEAM_INCOMPLETE",
            "message": "cut_seams must list at least one pair",
            "pairs": [],
        }
    pairs: list[dict[str, object]] = []
    for index, row in enumerate(raw, start=1):
        if not isinstance(row, Mapping):
            pairs.append({
                "pair": [f"seam-{index}-left", f"seam-{index}-right"],
                "frames": "",
                "invariants": {},
                "status": "NOT_COMPUTABLE",
                "code": "CUT_SEAM_INCOMPLETE",
                "codes": ["CUT_SEAM_INCOMPLETE"],
            })
            continue
        pairs.append(_one(row, index))
    failed = [item for item in pairs if item.get("status") != "PASS"]
    if not failed:
        return {"status": "PASS", "code": None, "message": "", "pairs": pairs}
    code = str(failed[0].get("code") or "CUT_SEAM_INCOMPLETE")
    frames = str(failed[0].get("frames") or "a cut seam")
    return {
        "status": "NOT_COMPUTABLE",
        "code": code,
        "message": f"{code}: {frames}",
        "pairs": pairs,
    }


def seam_event_name(report: Mapping[str, object]) -> str:
    """``SEAM_PASS`` only when every pair passed. Anything else is ``SEAM_FAIL``."""
    if report.get("status") == "PASS":
        return "SEAM_PASS"
    return "SEAM_FAIL"
