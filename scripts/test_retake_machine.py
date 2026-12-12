#!/usr/bin/env python3
"""Targeted retake reducer: every allowed transition, and every rejection.

The expected table is the spec. The reducer must match it. No provider call.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.gates.pre_render import evaluate_pre_render  # noqa: E402
from kubrick.qc.retake_machine import (  # noqa: E402
    ALLOWED,
    EVENTS,
    STATES,
    ShotTake,
    TakeEvent,
    TrimMeta,
    event_for_pre_render,
    reduce_board,
    reduce_shot,
)

# Spec table. A drift in either direction fails this file.
EXPECTED = {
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


def _axis_frame(shot: str, degrees: float) -> dict[str, object]:
    theta = math.radians(degrees)
    return {
        "frame_id": shot,
        "shot_id": shot,
        "camera_axis": {
            "camera": [math.cos(theta), math.sin(theta)],
            "axis_a": [0.0, 0.0],
            "axis_b": [1.0, 0.0],
        },
    }


def test_allowed_table_matches_the_spec() -> None:
    """The reducer table is the spec table, including the recovery and re-roll edges."""
    assert ALLOWED == EXPECTED
    assert set(STATES) == {
        "PLANNED", "PRE_RENDER_BLOCKED", "READY", "RENDERING", "CUT_SEAM_CHECK",
        "KEPT", "RETAKE_REQUIRED", "TRIMMED", "ABANDONED",
    }
    assert len(EVENTS) == 10


@pytest.mark.parametrize(
    ("state", "event", "nxt"),
    [(state, event, nxt) for (state, event), nxt in EXPECTED.items()],
)
def test_allowed_transition(state: str, event: str, nxt: str) -> None:
    """Each allowed pair moves to the spec state and returns a new shot."""
    shot = ShotTake("01", state, trim=TrimMeta(2.0) if state == "TRIMMED" else None)
    result = reduce_shot(shot, TakeEvent(event, active_core_seconds=2.4))
    assert result.ok is True
    assert result.code is None
    assert result.shot.state == nxt
    assert result.shot is not shot
    assert shot.state == state


@pytest.mark.parametrize(
    ("state", "event"),
    [
        (state, event)
        for state in STATES
        for event in EVENTS
        if (state, event) not in EXPECTED
    ],
)
def test_disallowed_transition_is_rejected(state: str, event: str) -> None:
    """A pair that is not in the spec table leaves the same shot in place."""
    shot = ShotTake("01", state)
    result = reduce_shot(shot, TakeEvent(event, active_core_seconds=2.4))
    assert result.ok is False
    assert result.code == "DISALLOWED_TRANSITION"
    assert result.shot is shot


@pytest.mark.parametrize("seconds", [1.8, 2.4, 3.5])
def test_trim_window_accepts_the_closed_interval(seconds: float) -> None:
    """1.8 and 3.5 are inside the active core."""
    result = reduce_shot(ShotTake("01", "KEPT"), TakeEvent("TRIM", active_core_seconds=seconds))
    assert result.ok is True
    assert result.shot.state == "TRIMMED"
    assert result.shot.trim is not None
    assert result.shot.trim.active_core_seconds == pytest.approx(seconds)


@pytest.mark.parametrize("seconds", [None, 1.79, 3.51])
def test_trim_window_rejects_outside_values(seconds: float | None) -> None:
    """A core outside 1.8 to 3.5 does not change the shot."""
    shot = ShotTake("01", "RETAKE_REQUIRED")
    result = reduce_shot(shot, TakeEvent("TRIM", active_core_seconds=seconds))
    assert result.ok is False
    assert result.code == "TRIM_WINDOW"
    assert result.shot is shot


def test_clear_take_resets_one_shot_and_keeps_the_sibling_object() -> None:
    """A targeted re-roll clears trim and codes on that shot only."""
    blocked = ShotTake("01", "RETAKE_REQUIRED", codes=("CUT_SEAM_WARDROBE",))
    sibling = ShotTake("02", "KEPT", trim=TrimMeta(2.2))
    board = {"01": blocked, "02": sibling}
    result = reduce_board(board, "01", TakeEvent("CLEAR_TAKE"))
    assert result.ok is True
    assert result.shots["01"].state == "PLANNED"
    assert result.shots["01"].trim is None
    assert result.shots["01"].codes == ()
    assert result.shots["02"] is sibling
    assert blocked.state == "RETAKE_REQUIRED"
    assert sibling.state == "KEPT"


def test_unknown_shot_does_not_insert_a_take() -> None:
    """An unknown id is rejected and the board values stay put."""
    sibling = ShotTake("02", "READY")
    result = reduce_board({"02": sibling}, "09", TakeEvent("PRE_RENDER_PASS"))
    assert result.ok is False
    assert result.code == "UNKNOWN_SHOT"
    assert result.shots["02"] is sibling
    assert "09" not in result.shots


def test_pre_render_fail_keeps_codes_until_revise() -> None:
    """A blocked shot records the diagnostic codes. Revise clears them."""
    failed = reduce_shot(
        ShotTake("01", "PLANNED"),
        TakeEvent("PRE_RENDER_FAIL", codes=("AXIS_CROSS_UNMOTIVATED",)),
    )
    assert failed.shot.state == "PRE_RENDER_BLOCKED"
    assert failed.shot.codes == ("AXIS_CROSS_UNMOTIVATED",)
    revised = reduce_shot(failed.shot, TakeEvent("REVISE"))
    assert revised.shot.state == "PLANNED"
    assert revised.shot.codes == ()


def test_gate_report_maps_onto_the_reducer() -> None:
    """A blocking report fails pre-render. A pass report readies the shot."""
    blocked = evaluate_pre_render(
        {"frames": [_axis_frame("01", 20), _axis_frame("02", -20)]},
        provider="keyframe",
    )
    assert blocked["blocks_spend"] is True
    failed = reduce_shot(ShotTake("02", "PLANNED"), event_for_pre_render(blocked))
    assert failed.shot.state == "PRE_RENDER_BLOCKED"
    assert "AXIS_CROSS_UNMOTIVATED" in failed.shot.codes
    ready = reduce_shot(ShotTake("02", "PLANNED"), event_for_pre_render({"status": "PASS"}))
    assert ready.shot.state == "READY"
