"""Format board checks, lock verdicts and operator recommendations."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from datetime import datetime, timezone
from typing import TYPE_CHECKING

from kubrick.gates.board_image_plan import DEFAULT_IDENTITY_THRESHOLD
from kubrick.gates.board_lock_checks import lock_verdicts, warn_only_rows

if TYPE_CHECKING:
    from kubrick.gates.board_image_gate import _Backends


_RECOMMENDATION = (
    "regenerate the board for this shot from the approved ref_pack identity views "
    "(one image, about 7 cr) and rerun the gate before any video spend"
)
# Most specific first. The first blocking code in this order names the result.
_PRIORITY = (
    "BOARD_GATE_CONFIG_INVALID",
    "BOARD_IMAGE_MISSING",
    "BOARD_IMAGE_UNREADABLE",
    "BOARD_REUSED_ON_CUT",
    "START_FRAME_HIDES_IDENTITY",
    "BOARD_IDENTITY_MISMATCH",
    "BOARD_LOCK_DETAIL_FAIL",
    "BOARD_IDENTITY_UNVERIFIED",
    "BOARD_LOCK_DETAIL_UNVERIFIED",
)


def _result(
    *,
    status: str,
    code: str,
    blocks: bool,
    message: str,
    checks: Sequence[Mapping[str, object]],
    warnings: Sequence[Mapping[str, object]],
    opt_out: bool = False,
    opt_out_reason: str = "",
    opt_out_source: str = "",
    backends: _Backends | None = None,
) -> dict[str, object]:
    result: dict[str, object] = {
        "status": status,
        "authority": "NOT_COMPUTABLE" if blocks else "PROPOSED",
        "code": code,
        "blocks_spend": blocks,
        "checked_before_spend": True,
        "default_on": True,
        "policy": "fail_closed",
        "opt_out": opt_out,
        "opt_out_reason": opt_out_reason or None,
        "opt_out_source": opt_out_source or None,
        "default_identity_threshold": DEFAULT_IDENTITY_THRESHOLD,
        "checks": [dict(item) for item in checks],
        "warnings": [dict(item) for item in warnings],
        "message": message,
        "checked_at": datetime.now(timezone.utc).isoformat(),
    }
    if blocks:
        result["recommendation"] = _RECOMMENDATION
    if backends is not None:
        result["backends"] = {
            "embedder": backends.embedder.name if backends.embedder else None,
            "embedder_error": backends.embed_error or None,
            "judge": backends.judge.name if backends.judge else None,
            "judge_error": backends.judge_error or None,
        }
    return result


def _summarize(
    checks: Sequence[Mapping[str, object]],
    warnings: Sequence[Mapping[str, object]],
    checked: int,
    backends: _Backends,
) -> dict[str, object]:
    warnings = [*warnings, *warn_only_rows(checks)]
    bad = [row for row in checks if row.get("status") in {"FAIL", "UNVERIFIED"}]
    if not bad:
        code = "BOARD_IMAGES_CLEAR" if checked else "NO_BOARD_IMAGES"
        message = (
            f"{checked} board image(s) passed identity and lock checks"
            if checked
            else "no paid shot carries a local board image"
        )
        passed = _result(
            status="PASS",
            code=code,
            blocks=False,
            message=message,
            checks=checks,
            warnings=warnings,
            backends=backends,
        )
        passed["locks"] = lock_verdicts(checks)
        return passed
    codes = {str(row.get("code")) for row in bad}
    code = next((item for item in _PRIORITY if item in codes), str(bad[0].get("code")))
    parts = []
    for row in bad:
        detail = row.get("detail")
        score = row.get("score")
        text = f"shot {row.get('shot')}: {row.get('code')}"
        if row.get("character"):
            text += f" {row.get('character')}"
        if score is not None:
            text += f" similarity {score} below {row.get('threshold')}"
        if row.get("lock_id") and row.get("answer") is not None:
            text += f" lock {row.get('lock_id')!r} answered {row.get('answer')}"
        elif row.get("lock_id"):
            text += f" lock {row.get('lock_id')!r}"
        if isinstance(detail, str) and detail:
            text += f" ({detail})"
        parts.append(text)
    message = "; ".join(parts) + f"; {_RECOMMENDATION}, or pass --board-image-opt-out REASON"
    blocked = _result(
        status="BLOCKED",
        code=code,
        blocks=True,
        message=message,
        checks=checks,
        warnings=warnings,
        backends=backends,
    )
    blocked["locks"] = lock_verdicts(checks)
    return blocked
