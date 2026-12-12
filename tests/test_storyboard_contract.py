"""Cross-layer reading rules for the same storyboard document."""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from kubrick.gates import board_image_plan, hold_scope
from kubrick.plan import continuity_locks, shot_plan
from kubrick.prompts import reference_lint


def test_frame_precedence_and_fallback():
    frame = {
        "shot_id": None,
        "provider_parameters": {
            "shot_id": " remote ",
            "join": {"chain_from": " a "},
            "characters": [" B "],
        },
    }
    assert continuity_locks.frame_field(frame, "shot_id") == " remote "
    assert continuity_locks.frame_id(frame, 2) == "frame-002"
    assert shot_plan.chain_source(frame) == "a"
    assert reference_lint.screen_mode(frame) == ("characters", ["B"])
    assert hold_scope.hold_labels(frame, 2) == {"frame-002"}
    assert reference_lint.screen_mode(dict(frame, cast=[])) == ("cast", [])
    assert shot_plan.chain_source(dict(frame, join={})) is None


def test_character_table_filters_non_records():
    person = {"name": "A"}
    result = board_image_plan.characters_of({"characters": {2: person, "bad": "B"}})
    assert result == {"2": person}
    assert result["2"] is person
    assert board_image_plan.characters_of({"characters": ["A"]}) == {}


def test_shared_identity_contract():
    from kubrick.plan import storyboard as board

    frame = {"frame_id": " F ", "provider_parameters": {"shot_id": " S "}}
    assert board.shot_labels(frame, 1) == {"F", "S"}
    assert board.shot_name(frame, 1) == "S"
    assert board.shot_labels({}, 1) == {"frame-001"}
    assert board.frames_of({"frames": [False, frame, None]}) == [frame]
    assert board.reference_id({"path": " a ", "mediaObjectId": "b"}) == "a"
    assert board.reference_id({"path": " ", "mediaObjectId": "b"}) == "b"
    assert board.reference_id({}) == "reference"
    assert shot_plan.chain_source is board.chain_source
    assert continuity_locks.frame_field is board.frame_field
    assert reference_lint.screen_mode is board.screen_mode
    assert board_image_plan.characters_of is board.characters_of
