"""Pure shot-take reducer.

``reduce_shot`` returns a new shot or a rejection. It does not mutate the
input and it does not call a provider. ``reduce_board`` applies one event to
one shot id and keeps every sibling object in place.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass

STATES = (
    "PLANNED",
    "PRE_RENDER_BLOCKED",
    "READY",
    "RENDERING",
    "CUT_SEAM_CHECK",
    "KEPT",
    "RETAKE_REQUIRED",
    "TRIMMED",
    "ABANDONED",
)
EVENTS = (
    "PRE_RENDER_FAIL",
    "PRE_RENDER_PASS",
    "REVISE",
    "START_RENDER",
    "RENDER_DONE",
    "SEAM_PASS",
    "SEAM_FAIL",
    "TRIM",
    "ABANDON",
    "CLEAR_TAKE",
)
ACTIVE_CORE_MIN = 1.8
ACTIVE_CORE_MAX = 3.5

# Allowed (state, event) -> next state. TRIM still requires the active-core window.
ALLOWED: dict[tuple[str, str], str] = {
    ("PLANNED", "PRE_RENDER_FAIL"): "PRE_RENDER_BLOCKED",
    ("PLANNED", "PRE_RENDER_PASS"): "READY",
    ("PRE_RENDER_BLOCKED", "REVISE"): "PLANNED",
    ("READY", "START_RENDER"): "RENDERING",
    ("RENDERING", "RENDER_DONE"): "CUT_SEAM_CHECK",
    ("CUT_SEAM_CHECK", "SEAM_PASS"): "KEPT",
    ("CUT_SEAM_CHECK", "SEAM_FAIL"): "RETAKE_REQUIRED",
    ("KEPT", "TRIM"): "TRIMMED",
    ("KEPT", "ABANDON"): "ABANDONED",
    ("KEPT", "CLEAR_TAKE"): "PLANNED",
    ("RETAKE_REQUIRED", "TRIM"): "TRIMMED",
    ("RETAKE_REQUIRED", "ABANDON"): "ABANDONED",
    ("RETAKE_REQUIRED", "CLEAR_TAKE"): "PLANNED",
    ("TRIMMED", "CLEAR_TAKE"): "PLANNED",
}


@dataclass(frozen=True)
class TrimMeta:
    """Active core kept after a trim. Seconds are inside 1.8 to 3.5."""

    active_core_seconds: float


@dataclass(frozen=True)
class ShotTake:
    """One shot's take. ``codes`` are the diagnostics that blocked pre-render."""

    shot_id: str
    state: str
    trim: TrimMeta | None = None
    codes: tuple[str, ...] = ()


@dataclass(frozen=True)
class TakeEvent:
    """One reducer event. ``active_core_seconds`` is read only for ``TRIM``."""

    name: str
    active_core_seconds: float | None = None
    codes: tuple[str, ...] = ()


@dataclass(frozen=True)
class ReduceResult:
    """A successful reduce carries the new shot. A rejection keeps ``shot`` as the input."""

    ok: bool
    shot: ShotTake
    code: str | None = None
    message: str = ""


@dataclass(frozen=True)
class BoardResult:
    """``shots`` always includes every id. On success only ``shot_id`` is replaced."""

    ok: bool
    shots: dict[str, ShotTake]
    shot_id: str
    code: str | None = None
    message: str = ""


def _core_ok(value: float | None) -> bool:
    if value is None or isinstance(value, bool):
        return False
    return ACTIVE_CORE_MIN - 1e-9 <= float(value) <= ACTIVE_CORE_MAX + 1e-9


def reduce_shot(shot: ShotTake, event: TakeEvent) -> ReduceResult:
    """Apply ``event`` to ``shot``. Disallowed pairs and a bad trim window do not change it."""
    nxt = ALLOWED.get((shot.state, event.name))
    if nxt is None:
        return ReduceResult(
            ok=False,
            shot=shot,
            code="DISALLOWED_TRANSITION",
            message=f"{shot.state} does not accept {event.name}",
        )
    trim = shot.trim
    codes = shot.codes
    if event.name == "TRIM":
        if not _core_ok(event.active_core_seconds):
            return ReduceResult(
                ok=False,
                shot=shot,
                code="TRIM_WINDOW",
                message="active core must be from 1.8 to 3.5 seconds",
            )
        trim = TrimMeta(active_core_seconds=float(event.active_core_seconds or 0.0))
    elif event.name == "PRE_RENDER_FAIL":
        codes = tuple(event.codes)
        trim = None
    elif event.name in {"REVISE", "CLEAR_TAKE", "PRE_RENDER_PASS"}:
        codes = ()
        trim = None
    elif nxt == "ABANDONED":
        trim = None
    return ReduceResult(
        ok=True,
        shot=ShotTake(shot_id=shot.shot_id, state=nxt, trim=trim, codes=codes),
    )


def reduce_board(
    shots: Mapping[str, ShotTake],
    shot_id: str,
    event: TakeEvent,
) -> BoardResult:
    """Copy the board and replace one shot. Unknown ids are ``UNKNOWN_SHOT``."""
    current = shots.get(shot_id)
    if current is None:
        return BoardResult(
            ok=False,
            shots=dict(shots),
            shot_id=shot_id,
            code="UNKNOWN_SHOT",
            message=f"unknown shot {shot_id}",
        )
    reduced = reduce_shot(current, event)
    if not reduced.ok:
        return BoardResult(
            ok=False,
            shots=dict(shots),
            shot_id=shot_id,
            code=reduced.code,
            message=reduced.message,
        )
    updated = dict(shots)
    updated[shot_id] = reduced.shot
    return BoardResult(ok=True, shots=updated, shot_id=shot_id)


def event_for_pre_render(report: Mapping[str, object]) -> TakeEvent:
    """Map a pre-render report onto ``PRE_RENDER_PASS`` or ``PRE_RENDER_FAIL``."""
    if report.get("blocks_spend") is True or report.get("status") == "NOT_COMPUTABLE":
        raw = report.get("diagnostics")
        codes: list[str] = []
        if isinstance(raw, list):
            for row in raw:
                if isinstance(row, Mapping) and row.get("blocking") is True:
                    code = row.get("code")
                    if isinstance(code, str) and code:
                        codes.append(code)
        if not codes and isinstance(report.get("code"), str):
            codes.append(str(report["code"]))
        return TakeEvent("PRE_RENDER_FAIL", codes=tuple(codes))
    return TakeEvent("PRE_RENDER_PASS")
