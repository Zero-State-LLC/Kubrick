#!/usr/bin/env python3
"""Craft gates and the cut-seam contract.

No network, no model, and no image decode. External behavior is the status
and the diagnostic code. The retake reducer is covered in test_retake_machine.
"""

from __future__ import annotations

import math
import os
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.adapters.adapt_provider import adapt  # noqa: E402
from kubrick.gates.craft_budget import budget_part  # noqa: E402
from kubrick.gates.craft_geometry import axis_part  # noqa: E402
from kubrick.gates.pre_render import evaluate_pre_render  # noqa: E402
from kubrick.gates.provider_mutex import mutex_diagnostics  # noqa: E402
from kubrick.plan.cut_boundary import cut_boundary_diagnostics  # noqa: E402
from kubrick.plan.reference_slots import reference_slot_diagnostics  # noqa: E402
from kubrick.plan.scene_lock import scene_lock_diagnostics  # noqa: E402
from kubrick.plan.shot_plan import collect_prep  # noqa: E402
from kubrick.prompts.prompt_guardrails import (  # noqa: E402
    GUARDRAIL_BLOCKING,
    guardrail_findings,
)
from kubrick.providers.video_runbook import runbook  # noqa: E402
from kubrick.qc.cut_seam import INVARIANTS, seam_event_name, seam_report  # noqa: E402
from kubrick.qc.video_cut_qa import cut_qa  # noqa: E402

_JEV_ENV = (
    "KUBRICK_JEV_TIMEOUT",
    "KUBRICK_JEV_URL",
    "KUBRICK_JEV_VERDICTS",
    "KUBRICK_JEV_OVERRIDE",
)


def _codes(rows: list[dict[str, object]]) -> set[str]:
    return {str(row["code"]) for row in rows}


def _axis_frame(shot: str, degrees: float, **extra: object) -> dict[str, object]:
    theta = math.radians(degrees)
    block: dict[str, object] = {
        "camera": [math.cos(theta), math.sin(theta)],
        "axis_a": [0.0, 0.0],
        "axis_b": [1.0, 0.0],
    }
    block.update(extra)
    return {"frame_id": shot, "shot_id": shot, "camera_axis": block}


def _words(count: int) -> str:
    return " ".join(f"w{index}" for index in range(count))


def _clear_jev() -> dict[str, str | None]:
    saved = {key: os.environ.get(key) for key in _JEV_ENV}
    for key in _JEV_ENV:
        os.environ.pop(key, None)
    return saved


def _restore(saved: dict[str, str | None]) -> None:
    for key, value in saved.items():
        if value is None:
            os.environ.pop(key, None)
        else:
            os.environ[key] = value


def _generation() -> dict[str, object]:
    rows = [
        {
            "shot": shot,
            "mode": "new_generation",
            "generated_seconds": 5,
            "estimate_available": False,
        }
        for shot in ("01", "02")
    ]
    return {"generation_plan": rows, "edit_plan": [], "final_clock": 10}


def test_axis_cross_flags_opposite_sides() -> None:
    """Cameras on opposite sides of the axis, outside the corridor, are refused."""
    part = axis_part({}, [_axis_frame("01", 20), _axis_frame("02", -20)])
    assert "AXIS_CROSS_UNMOTIVATED" in _codes(part["diagnostics"])


def test_axis_corridor_allows_a_camera_on_the_line() -> None:
    """Eight degrees is still on the line, so it does not form a cross."""
    part = axis_part({}, [_axis_frame("01", 8), _axis_frame("02", -20)])
    assert part["diagnostics"] == []


def test_axis_just_outside_the_corridor_is_a_side() -> None:
    """A pair just past eight degrees on both sides is a cross."""
    part = axis_part({}, [_axis_frame("01", 8.2), _axis_frame("02", -8.2)])
    assert "AXIS_CROSS_UNMOTIVATED" in _codes(part["diagnostics"])


def test_motivated_crossing_is_allowed() -> None:
    """The later shot may cross when it declares a motivation."""
    part = axis_part({}, [_axis_frame("01", 20), _axis_frame("02", -20, motivated=True)])
    assert part["diagnostics"] == []


def test_missing_axis_vector_fails_closed() -> None:
    """A declared axis without a camera point is not computable."""
    frame = {"frame_id": "01", "camera_axis": {"axis_a": [0, 0], "axis_b": [1, 0]}}
    part = axis_part({}, [frame, _axis_frame("02", 20)])
    assert "AXIS_VECTOR_MISSING" in _codes(part["diagnostics"])


def test_degenerate_axis_fails_closed() -> None:
    """A zero-length axis cannot name a side."""
    frame = {
        "frame_id": "01",
        "camera_axis": {"camera": [1, 0], "axis_a": [0, 0], "axis_b": [0, 0]},
    }
    part = axis_part({}, [frame])
    assert "AXIS_DEGENERATE" in _codes(part["diagnostics"])


def test_word_budget_allows_twelve_words_on_ten_seconds() -> None:
    """The default rate is 12 words per 10 seconds."""
    frame = {"frame_id": "01", "duration_seconds": 10, "dialogue": _words(12)}
    part = budget_part({}, [frame])
    assert part["diagnostics"] == []


def test_word_budget_refuses_the_thirteenth_word() -> None:
    """One word over the default rate blocks."""
    frame = {"frame_id": "01", "duration_seconds": 10, "speech_lines": [_words(13)]}
    part = budget_part({}, [frame])
    assert "WORD_BUDGET_EXCEEDED" in _codes(part["diagnostics"])


def test_word_budget_honors_a_contract_rate_and_counts_action() -> None:
    """A contract rate replaces 12, and action text counts only under that contract."""
    spoken = {"frame_id": "01", "duration_seconds": 10, "dialogue": "hi", "action": _words(19)}
    assert budget_part({}, [spoken])["diagnostics"] == []
    contracted = budget_part({"word_budget": {"words_per_10s": 20}}, [spoken])
    assert contracted["diagnostics"] == []
    tight = budget_part({"word_budget": {"words_per_10s": 12}}, [spoken])
    assert "WORD_BUDGET_EXCEEDED" in _codes(tight["diagnostics"])


def test_word_budget_sums_a_shared_clip() -> None:
    """Shots that share a clip_id share one word budget."""
    frames = [
        {"frame_id": "01", "clip_id": "c", "duration_seconds": 5, "dialogue": _words(6)},
        {"frame_id": "02", "clip_id": "c", "duration_seconds": 5, "dialogue": _words(7)},
    ]
    part = budget_part({}, frames)
    assert "WORD_BUDGET_EXCEEDED" in _codes(part["diagnostics"])


def test_word_budget_missing_duration_fails_closed() -> None:
    """Spoken text with no positive duration is not computable."""
    part = budget_part({}, [{"frame_id": "01", "spoken": "hello there"}])
    assert "WORD_BUDGET_DURATION_MISSING" in _codes(part["diagnostics"])


def test_speaker_prefix_is_not_a_spoken_word() -> None:
    """The character label before a colon is not part of the budget."""
    frame = {"frame_id": "01", "duration_seconds": 10, "dialogue": "ada: " + _words(12)}
    assert budget_part({}, [frame])["diagnostics"] == []


@pytest.mark.parametrize(
    ("provider", "frame", "code"),
    [
        (
            "Veo 3.1",
            {"first_frame": "a.png", "reference_images": ["b.png"]},
            "PROVIDER_MUTEX_VEO_FIRST_FRAME_REFERENCES",
        ),
        (
            "veo_3.1",
            {"startImage": {"id": "a"}, "referenceImages": ["b.png"]},
            "PROVIDER_MUTEX_VEO_FIRST_FRAME_REFERENCES",
        ),
        (
            "MiniMax H3",
            {"reference_video": "move.mp4", "last_frame": "end.png"},
            "PROVIDER_MUTEX_MINIMAX_REF_VIDEO_FRAMES",
        ),
        (
            "minimax_h3",
            {"referenceVideo": "move.mp4", "mode": "first_last_frame"},
            "PROVIDER_MUTEX_MINIMAX_REF_VIDEO_FRAMES",
        ),
    ],
)
def test_provider_mutex_fails_closed(provider: str, frame: dict[str, object], code: str) -> None:
    """The named forbidden pairs return a structured code."""
    rows = mutex_diagnostics(provider, [{"frame_id": "01", **frame}])
    assert _codes(rows) == {code}


def test_provider_mutex_allows_each_input_alone_and_ignores_other_providers() -> None:
    """A single allowed input, and a non-gated provider, produce no diagnostic."""
    assert mutex_diagnostics("veo-3.1", [{"frame_id": "01", "first_frame": "a.png"}]) == []
    assert mutex_diagnostics("veo-3.1", [{"frame_id": "01", "reference_images": ["b.png"]}]) == []
    assert mutex_diagnostics("minimax-h3", [{"frame_id": "01", "reference_video": "m.mp4"}]) == []
    assert mutex_diagnostics("minimax-h3", [{"frame_id": "01", "first_frame": "a.png"}]) == []
    assert mutex_diagnostics("keyframe", [{
        "frame_id": "01", "first_frame": "a.png", "reference_images": ["b.png"],
    }]) == []


def _sheet_frame(shot: str, **extra: object) -> dict[str, object]:
    frame: dict[str, object] = {
        "frame_id": shot,
        "shot_id": shot,
        "room_id": "kitchen",
        "lighting_state": "day-north",
        "focal_length_mm": 35,
        "camera_height_m": 1.4,
        "light_direction": "north",
    }
    frame.update(extra)
    return frame


def _sheet(shots: list[str]) -> dict[str, object]:
    return {
        "contact_sheets": [{
            "id": "sheet-a",
            "room_id": "kitchen",
            "lighting_state": "day-north",
            "shots": shots,
        }],
    }


def test_room_and_lighting_locks_and_pins() -> None:
    """A sheet has one room and one lighting state. Each shot pins three values."""
    clean = scene_lock_diagnostics(_sheet(["01"]), [_sheet_frame("01")])
    assert clean == []
    room = scene_lock_diagnostics(_sheet(["01"]), [_sheet_frame("01", room_id="bedroom")])
    assert "ROOM_LOCK_BROKEN" in _codes(room)
    light = scene_lock_diagnostics(_sheet(["01"]), [_sheet_frame("01", lighting_state="night")])
    assert "LIGHTING_LOCK_BROKEN" in _codes(light)
    missing = scene_lock_diagnostics(_sheet(["01"]), [_sheet_frame("01", focal_length_mm=None)])
    assert "PIN_MISSING" in _codes(missing)
    bad_light = scene_lock_diagnostics(_sheet(["01"]), [_sheet_frame("01", light_direction="up")])
    assert "PIN_MISSING" in _codes(bad_light)


def test_prop_identity_persists_until_a_visible_state_change() -> None:
    """A new identity without state_change is refused. A declared change is kept."""
    document = {"prop_invariants": [{"id": "mug", "identity": "blue-ceramic"}]}
    broken = [
        {"frame_id": "01", "prop_identity": {"mug": "blue-ceramic"}},
        {"frame_id": "02", "prop_identity": {"mug": "cracked-ceramic"}},
    ]
    assert "PROP_IDENTITY_BROKEN" in _codes(scene_lock_diagnostics(document, broken))
    changed = [
        broken[0],
        {
            "frame_id": "02",
            "prop_identity": {"mug": "cracked-ceramic"},
            "prop_actions": [{"id": "mug", "state_change": True}],
        },
        {"frame_id": "03", "prop_identity": {"mug": "cracked-ceramic"}},
    ]
    assert scene_lock_diagnostics(document, changed) == []


def _slots(extra: list[dict[str, object]] | None = None) -> dict[str, object]:
    rows: list[dict[str, object]] = [
        {"role": "identity", "id": "face"},
        {"role": "room_plate", "id": "kitchen"},
        {"role": "camera_motion", "id": "dolly"},
    ]
    for angle in ("front", "quarter", "profile", "full body"):
        rows.append({"role": "character_sheet", "angle": angle, "character": "ada"})
    if extra:
        rows.extend(extra)
    return {"reference_slots": rows}


def test_reference_slots_require_roles_and_four_angles() -> None:
    """The three roles and the four angles pass. A gap or a repeat fails closed."""
    assert reference_slot_diagnostics(_slots()) == []
    missing = _slots()
    assert isinstance(missing["reference_slots"], list)
    missing["reference_slots"] = [
        row for row in missing["reference_slots"] if row.get("role") != "room_plate"
    ]
    assert "REFERENCE_SLOT_MISSING" in _codes(reference_slot_diagnostics(missing))
    duplicated = _slots([{"role": "identity", "id": "other"}])
    assert "REFERENCE_SLOT_DUPLICATE" in _codes(reference_slot_diagnostics(duplicated))
    partial = {
        "reference_slots": [
            {"role": "identity", "id": "face"},
            {"role": "room_plate", "id": "kitchen"},
            {"role": "camera_motion", "id": "dolly"},
            {"role": "character_sheet", "angle": "front", "character": "ada"},
        ],
    }
    assert "CHARACTER_SHEET_INCOMPLETE" in _codes(reference_slot_diagnostics(partial))
    unknown = _slots([{"role": "style", "id": "x"}])
    assert "REFERENCE_SLOT_ROLE" in _codes(reference_slot_diagnostics(unknown))


def test_wardrobe_restatement_is_a_warning_and_does_not_block() -> None:
    """Garment prose with a wardrobe lock warns. The same prose without a lock does not."""
    warned = guardrail_findings("she wears a red coat", {"wardrobe_lock": "navy wool coat"})
    assert "WARDROBE_REDESCRIBED" in {row["code"] for row in warned}
    assert "WARDROBE_REDESCRIBED" not in GUARDRAIL_BLOCKING
    assert guardrail_findings("she opens the door", {"wardrobe_lock": "navy wool coat"}) == []
    assert "WARDROBE_REDESCRIBED" not in {
        row["code"] for row in guardrail_findings("she wears a red coat", {})
    }


def test_hard_cut_cannot_chain_the_previous_tail() -> None:
    """A hard cut restarts on a scene keyframe. A continuous move or a mask may use the tail."""
    blind = {"frame_id": "02", "transition": "hard_cut", "start_source": "previous_last"}
    assert "BLIND_LAST_FRAME_CHAIN" in _codes(cut_boundary_diagnostics([blind]))
    keyframe = {"frame_id": "02", "transition": "hard_cut", "start_source": "scene_keyframe"}
    assert cut_boundary_diagnostics([keyframe]) == []
    continuous = {"frame_id": "02", "transition": "continuous", "start_source": "previous_last"}
    assert cut_boundary_diagnostics([continuous]) == []
    masked = {
        "frame_id": "02",
        "transition": "hard_cut",
        "start_source": "previous_last",
        "mask": "foreground",
    }
    assert cut_boundary_diagnostics([masked]) == []
    wipe = {"frame_id": "02", "transition": "wipe", "chain_from_last_frame": True}
    assert cut_boundary_diagnostics([wipe]) == []


def test_plain_join_cut_is_not_treated_as_a_blind_chain() -> None:
    """Existing join: cut and chain_from rows do not engage the new tail-frame ban."""
    assert cut_boundary_diagnostics([{"frame_id": "02", "join": "cut"}]) == []
    assert cut_boundary_diagnostics([{"frame_id": "02", "join": {"chain_from": "01"}}]) == []


def test_extension_requires_a_settled_last_frame() -> None:
    """Mid-motion and a missing settled flag both refuse the extension."""
    moving = {"frame_id": "01", "extend": True, "last_frame": "mid_motion"}
    assert "MID_MOTION_EXTENSION" in _codes(cut_boundary_diagnostics([moving]))
    missing = {"frame_id": "01", "extend": True}
    assert "LAST_FRAME_UNSETTLED" in _codes(cut_boundary_diagnostics([missing]))
    settled = {"frame_id": "01", "extend": True, "last_frame": "settled"}
    assert cut_boundary_diagnostics([settled]) == []


def _seam(**answers: object) -> dict[str, object]:
    row: dict[str, object] = {"left_shot": "01", "right_shot": "02"}
    for name in INVARIANTS:
        row[name] = answers.get(name, "yes")
    return row


def test_cut_seam_passes_when_every_invariant_is_yes() -> None:
    """Five yes answers pass, and the pair names the trimmed frames."""
    report = seam_report({"cut_seams": [_seam()]})
    assert report["status"] == "PASS"
    assert seam_event_name(report) == "SEAM_PASS"
    pairs = report["pairs"]
    assert isinstance(pairs, list)
    assert pairs[0]["frames"] == (
        "last trimmed frame of shot 01 | first trimmed frame of shot 02"
    )


@pytest.mark.parametrize("name", list(INVARIANTS))
def test_cut_seam_each_no_fails_closed(name: str) -> None:
    """Each invariant has its own code. A no does not call a model."""
    report = seam_report({"cut_seams": [_seam(**{name: "no"})]})
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["code"] == f"CUT_SEAM_{name.upper()}"
    assert seam_event_name(report) == "SEAM_FAIL"


def test_cut_seam_missing_answer_is_not_computable() -> None:
    """A gap, or a value that is not yes or no, fails closed."""
    row = _seam()
    del row["wardrobe"]
    report = seam_report({"cut_seams": [row]})
    assert report["code"] == "CUT_SEAM_INCOMPLETE"
    vague = seam_report({"cut_seams": [_seam(screen_sides="maybe")]})
    assert vague["code"] == "CUT_SEAM_INCOMPLETE"
    assert seam_report({})["status"] == "SKIP"


def test_storyboard_prep_records_a_room_lock_error() -> None:
    """collect_prep is the storyboard seam for a broken room lock."""
    frame = _sheet_frame("01", room_id="bedroom")
    prep = collect_prep(_sheet(["01"]), [frame], "generic")
    assert any(item.startswith("ROOM_LOCK_BROKEN:") for item in prep.errors)


def test_cut_qa_records_a_failed_seam_and_does_not_execute() -> None:
    """cut-qa attaches the contract and stays prep-only."""
    document = {
        "frames": [{"frame_id": "01"}, {"frame_id": "02"}],
        "cut_seams": [_seam(wardrobe="no")],
    }
    plan = {
        "edit_plan": [
            {"shot": "01", "in": 0, "out": 2},
            {"shot": "02", "in": 0, "out": 2},
        ],
        "final_clock": 4,
    }
    result = cut_qa(document, plan, "final.mp4", 0.3, 0.1)
    assert result["executes"] is False
    assert result["status"] == "NOT_COMPUTABLE"
    assert result["code"] == "CUT_SEAM_WARDROBE"
    assert result["commands"]


def test_adapt_records_the_veo_mutex_code() -> None:
    """adapt fails closed with the Veo mutex code and does not call a provider."""
    packet = {
        "validation": {"status": "VALID", "errors": []},
        "provider": "generic",
        "source_graph_id": "g1",
        "frames": [{
            "frame_id": "f1",
            "prompt": "a door opens",
            "first_frame": "a.png",
            "reference_images": ["b.png"],
        }],
        "private_state_policy": {},
    }
    result = adapt(packet, "veo-3.1")
    errors = result["validation"]["errors"]
    assert result["validation"]["status"] == "INVALID"
    assert any("PROVIDER_MUTEX_VEO_FIRST_FRAME_REFERENCES" in item for item in errors)


def test_runbook_blocks_an_axis_cross_before_spend() -> None:
    """An unmotivated cross returns NOT_COMPUTABLE and no credit figure."""
    document = {
        "frames": [_axis_frame("01", 20), _axis_frame("02", -20)],
        "budget_cap_credits": 1000,
    }
    saved = _clear_jev()
    try:
        result = runbook(document, _generation(), "keyframe", None)
    finally:
        _restore(saved)
    assert result["status"] == "NOT_COMPUTABLE"
    assert result["code"] == "AXIS_CROSS_UNMOTIVATED"
    assert "spend_estimate" not in result
    assert "ops" not in result


def test_runbook_without_craft_fields_stays_proposed() -> None:
    """A plan that does not engage a craft check keeps the previous payload shape."""
    document = {
        "frames": [
            {"frame_id": "f1", "shot_id": "01", "duration_seconds": 4},
            {"frame_id": "f2", "shot_id": "02", "duration_seconds": 4},
        ],
        "budget_cap_credits": 1000,
    }
    saved = _clear_jev()
    try:
        result = runbook(document, _generation(), "keyframe", None)
    finally:
        _restore(saved)
    assert result["status"] == "PROPOSED", result
    assert "pre_render" not in result
    assert "spend_estimate" in result


def test_skipped_checks_do_not_engage_on_an_empty_plan() -> None:
    """No craft fields and a non-gated provider is SKIP."""
    report = evaluate_pre_render({"frames": [{"frame_id": "01"}]}, provider="keyframe")
    assert report["status"] == "SKIP"
    assert report["blocks_spend"] is False
