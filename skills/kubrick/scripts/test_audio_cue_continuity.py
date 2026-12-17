"""Diegetic audio cues across beats. External status and error codes."""
from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.plan.audio_cue_continuity import (  # noqa: E402
    DIALOGUE_DUCK_DB,
    validate_audio_cues,
)
from kubrick.providers.video_cues import MIX_VARIANTS  # noqa: E402


def board(beats: list[dict[str, object]], **extra: object) -> dict[str, object]:
    body: dict[str, object] = {"storyboard_id": "sb", "beats": beats}
    body.update(extra)
    return body


def cue(cue_id: str, kind: str, state: str = "playing", **extra: object) -> dict[str, object]:
    row: dict[str, object] = {"cue_id": cue_id, "kind": kind, "state": state}
    row.update(extra)
    return row


def beat(
    beat_id: str,
    cues: list[dict[str, object]] | None = None,
    *,
    omit: bool = False,
) -> dict[str, object]:
    row: dict[str, object] = {"beat_id": beat_id}
    if not omit:
        row["audio_cues"] = [] if cues is None else cues
    return row


def _codes(result: dict[str, object]) -> list[str]:
    errors = result["errors"]
    assert isinstance(errors, list)
    return [str(item["code"]) for item in errors if isinstance(item, dict)]


def test_duck_floor_matches_the_ducked_mix_variant() -> None:
    """The deterministic floor is the music bed layer, not the v4 summed bed."""
    ducked = next(item for item in MIX_VARIANTS if item["name"] == "ducked")
    assert DIALOGUE_DUCK_DB == ducked["music_under_dialogue_db"]
    assert DIALOGUE_DUCK_DB == -12


def test_persisted_ambience_may_continue_without_a_new_declaration() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience")]),
        beat("b2", [cue("rain", "ambience")]),
    ]))
    assert result["status"] == "VALID"
    assert result["errors"] == []
    transitions = result["transitions"]
    assert isinstance(transitions, list) and transitions[0]["status"] == "VALID"


def test_dropping_a_persisted_bed_is_an_unexplained_reset() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience")]),
        beat("b2", []),
    ]))
    assert result["status"] == "INVALID"
    assert "UNEXPLAINED_AUDIO_RESET" in _codes(result)
    errors = result["errors"]
    assert isinstance(errors, list)
    assert errors[0]["cue_id"] == "rain"
    assert errors[0]["beat_id"] == "b2"


def test_a_declared_stop_explains_the_exit() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience")]),
        beat("b2", [cue("rain", "ambience", "absent", declared_change="stop")]),
    ]))
    assert result["status"] == "VALID"


def test_a_new_music_bed_needs_a_start_after_the_first_beat() -> None:
    refused = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience")]),
        beat("b2", [cue("rain", "ambience"), cue("theme", "music_bed")]),
    ]))
    assert refused["status"] == "INVALID"
    assert "UNEXPLAINED_AUDIO_RESET" in _codes(refused)
    allowed = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience")]),
        beat("b2", [
            cue("rain", "ambience"),
            cue("theme", "music_bed", declared_change="start"),
        ]),
    ]))
    assert allowed["status"] == "VALID"


def test_the_first_beat_establishes_cues_without_start() -> None:
    result = validate_audio_cues(board([beat("b1", [cue("rain", "ambience")])]))
    assert result["status"] == "VALID"
    assert result["transitions"] == []


def test_dialogue_against_a_playing_bed_fails_clearance() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("theme", "music_bed"), cue("line", "dialogue")]),
    ]))
    assert result["status"] == "INVALID"
    assert _codes(result) == ["DIALOGUE_CLEARANCE"]


def test_a_ducked_bed_clears_dialogue_at_the_floor() -> None:
    ducked = validate_audio_cues(board([
        beat("b1", [
            cue("theme", "music_bed", "ducked"),
            cue("line", "dialogue"),
        ]),
    ]))
    assert ducked["status"] == "VALID"
    stated = validate_audio_cues(board([
        beat("b1", [
            cue("theme", "music_bed", "ducked", clearance={"duck_db": -12}),
            cue("line", "dialogue"),
        ]),
    ]))
    assert stated["status"] == "VALID"
    shallow = validate_audio_cues(board([
        beat("b1", [
            cue("theme", "music_bed", "ducked", clearance={"duck_db": -3}),
            cue("line", "dialogue"),
        ]),
    ]))
    assert shallow["status"] == "INVALID"
    assert _codes(shallow) == ["DIALOGUE_CLEARANCE"]


def test_ambience_is_not_a_music_bed() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience"), cue("line", "dialogue")]),
    ]))
    assert result["status"] == "VALID"


def test_one_shot_foley_may_appear_and_vanish() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("door", "foley")]),
        beat("b2", []),
    ]))
    assert result["status"] == "VALID"


def test_persisted_foley_cannot_vanish() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("door", "foley", persist=True)]),
        beat("b2", []),
    ]))
    assert result["status"] == "INVALID"
    assert "UNEXPLAINED_AUDIO_RESET" in _codes(result)


def test_omitted_cue_key_inherits_the_persisted_bed() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience")]),
        beat("b2", omit=True),
    ]))
    assert result["status"] == "VALID"
    transitions = result["transitions"]
    assert isinstance(transitions, list)
    assert transitions[0]["carried_out"] == ["rain"]


def test_an_unducked_bed_needs_a_declaration() -> None:
    refused = validate_audio_cues(board([
        beat("b1", [cue("theme", "music_bed", "ducked")]),
        beat("b2", [cue("theme", "music_bed", "playing")]),
    ]))
    assert refused["status"] == "INVALID"
    allowed = validate_audio_cues(board([
        beat("b1", [cue("theme", "music_bed", "ducked")]),
        beat("b2", [cue("theme", "music_bed", "playing", declared_change="unduck")]),
    ]))
    assert allowed["status"] == "VALID"


def test_a_declared_start_on_a_continuing_cue_is_not_computable() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience")]),
        beat("b2", [cue("rain", "ambience", declared_change="start")]),
    ]))
    assert result["status"] == "NOT_COMPUTABLE"
    assert "CONTRADICTORY_CUE_CHANGE" in _codes(result)
    assert result["transitions"] == []


def test_replace_explains_a_bed_change() -> None:
    result = validate_audio_cues(board([
        beat("b1", [cue("bed-a", "music_bed")]),
        beat("b2", [cue("bed-b", "music_bed", declared_change="replace", replaces="bed-a")]),
    ]))
    assert result["status"] == "VALID", result
    missing = validate_audio_cues(board([
        beat("b1", [cue("bed-a", "music_bed")]),
        beat("b2", [cue("bed-b", "music_bed", declared_change="replace")]),
    ]))
    assert missing["status"] == "NOT_COMPUTABLE"


def test_malformed_documents_fail_closed() -> None:
    missing_id = validate_audio_cues(board([{"audio_cues": [cue("rain", "ambience")]}]))
    assert missing_id["status"] == "NOT_COMPUTABLE"
    unknown = validate_audio_cues(board([beat("b1", [cue("rain", "score")])]))
    assert unknown["status"] == "NOT_COMPUTABLE"
    duplicate = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience"), cue("rain", "ambience")]),
    ]))
    assert duplicate["status"] == "NOT_COMPUTABLE"
    both = validate_audio_cues({
        "beats": [beat("b1", [])],
        "frames": [beat("b1", [])],
    })
    assert both["status"] == "NOT_COMPUTABLE"
    assert validate_audio_cues([])["status"] == "NOT_COMPUTABLE"
    assert validate_audio_cues(board([]))["status"] == "NOT_COMPUTABLE"
    bad_duck = validate_audio_cues(board([
        beat("b1", [cue("theme", "music_bed", "ducked", clearance={"duck_db": "loud"})]),
    ]))
    assert bad_duck["status"] == "NOT_COMPUTABLE"
    listed = validate_audio_cues(board([
        beat("b1", [{"cue_id": "c", "kind": [], "state": "playing"}]),
    ]))
    assert listed["status"] == "NOT_COMPUTABLE"
    assert listed["errors"][0]["code"] == "CONTRACT_INVALID"
    changed = validate_audio_cues(board([
        beat("b1", [cue("rain", "ambience", declared_change=["start"])]),
    ]))
    assert changed["status"] == "NOT_COMPUTABLE"


def test_frames_alias_matches_the_storyboard_carrier() -> None:
    result = validate_audio_cues({
        "storyboard_id": "sb",
        "frames": [
            {"frame_id": "f1", "audio_cues": [cue("rain", "ambience")]},
            {"frame_id": "f2", "audio_cues": [cue("rain", "ambience")]},
        ],
    })
    assert result["status"] == "VALID"
    assert result["storyboard_id"] == "sb"
