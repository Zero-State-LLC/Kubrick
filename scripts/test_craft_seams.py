#!/usr/bin/env python3
"""Review seams: speech shapes, adapter prep contracts, and explicit tail chains.

No network and no model. Each test is the external refusal the review named.
"""

from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.gates.craft_budget import budget_part  # noqa: E402
from kubrick.plan.cut_boundary import cut_boundary_diagnostics  # noqa: E402
from kubrick.plan.planning_fields import (  # noqa: E402
    document_from_sources,
    planning_root_fields,
)
from kubrick.plan.shot_plan import collect_prep  # noqa: E402


def _words(count: int) -> str:
    return " ".join(f"w{index}" for index in range(count))


def _codes(rows: list[dict[str, object]]) -> set[str]:
    return {str(row["code"]) for row in rows}


def test_speech_lines_object_counts_toward_the_budget() -> None:
    """speech.lines is the shape the keyframe adapter sends."""
    frame = {
        "frame_id": "01",
        "duration_seconds": 10,
        "speech": {"lines": [_words(30)]},
    }
    report = budget_part({}, [frame])
    assert report["engaged"] is True
    assert "WORD_BUDGET_EXCEEDED" in _codes(report["diagnostics"])


def test_mapped_dialogue_counts_its_line() -> None:
    """A single {character, line} mapping is spoken text, in dialogue and speech_lines."""
    dialogue = {
        "frame_id": "01",
        "duration_seconds": 10,
        "dialogue": {"character": "ada", "line": _words(13)},
    }
    speech_lines = {
        "frame_id": "01",
        "duration_seconds": 10,
        "speech_lines": {"character": "ada", "line": "hello"},
    }
    assert "WORD_BUDGET_EXCEEDED" in _codes(budget_part({}, [dialogue])["diagnostics"])
    spoken = budget_part({}, [speech_lines])
    assert spoken["engaged"] is True
    assert spoken["diagnostics"] == []


def test_adapter_prep_keeps_room_slot_and_prop_contracts() -> None:
    """document_from_sources must not drop the contracts collect_prep checks."""
    frame = {
        "frame_id": "01",
        "shot_id": "01",
        "room_id": "bedroom",
        "lighting_state": "day-north",
        "focal_length_mm": 35,
        "camera_height_m": 1.4,
        "light_direction": "north",
        "prop_identity": {"mug": "cracked"},
    }
    storyboard = {
        "contact_sheets": [{
            "id": "sheet-a",
            "room_id": "kitchen",
            "lighting_state": "day-north",
            "shots": ["01"],
        }],
        "reference_slots": [{"role": "identity"}],
        "prop_invariants": [{"id": "mug", "identity": "blue-ceramic"}],
        "frames": [frame],
    }
    document = document_from_sources({"graph_id": "g"}, storyboard)
    assert document["contact_sheets"] == storyboard["contact_sheets"]
    assert document["reference_slots"] == storyboard["reference_slots"]
    assert document["prop_invariants"] == storyboard["prop_invariants"]
    assert "contact_sheets" not in planning_root_fields(storyboard)
    errors = collect_prep(document, [frame], "generic").errors
    codes = {item.split(":", 1)[0] for item in errors}
    assert "ROOM_LOCK_BROKEN" in codes
    assert "REFERENCE_SLOT_MISSING" in codes
    assert "PROP_IDENTITY_BROKEN" in codes


def test_explicit_tail_chain_needs_an_allowed_transition() -> None:
    """A bare tail chain, or a dissolve, is not a continuous move or a mask."""
    bare = {"frame_id": "02", "chain_from_last_frame": True}
    dissolve = {"frame_id": "02", "transition": "dissolve", "start_source": "previous_last"}
    assert "BLIND_LAST_FRAME_CHAIN" in _codes(cut_boundary_diagnostics([bare]))
    assert "BLIND_LAST_FRAME_CHAIN" in _codes(cut_boundary_diagnostics([dissolve]))
    assert cut_boundary_diagnostics([{"frame_id": "02", "join": "cut"}]) == []
