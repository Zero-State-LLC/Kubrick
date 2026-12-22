"""Opt-in THEREFORE / BUT causal-chain gate."""
from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.gates.causal_chain import evaluate  # noqa: E402

_PASS_TRACE = [
    "UNVERIFIED",
    "CHECKING_EDGES",
    "CHECKING_CADENCE",
    "CHECKING_GROUNDING",
    "BLIND_READ_CHECK",
    "PASSED",
]


def _codes(result: dict[str, object]) -> list[str]:
    rows = result["violations"]
    assert isinstance(rows, list)
    return [row["code"] for row in rows if isinstance(row, dict)]


def _beat(beat_id: str, **extra: object) -> dict[str, object]:
    row: dict[str, object] = {"beat_id": beat_id, "text": "A figure waits in the hall."}
    row.update(extra)
    return row


def _chain(*beats: dict[str, object]) -> dict[str, object]:
    return {"beats": list(beats)}


def _therefore(beat_id: str, **extra: object) -> dict[str, object]:
    row = _beat(
        beat_id,
        transition_type="THEREFORE",
        causal_link="The pressure holds, so the latch gives way.",
    )
    row.update(extra)
    return row


def _but(beat_id: str, **extra: object) -> dict[str, object]:
    row = _beat(
        beat_id,
        transition_type="BUT",
        causal_link="She tries the latch, but the latch stays shut.",
    )
    row.update(extra)
    return row


def test_unmarked_storyboard_stays_unverified() -> None:
    result = evaluate({
        "frames": [
            {"frame_id": "f1", "prompt": "wide shot of a street", "duration_seconds": 4},
            {"frame_id": "f2", "prompt": "close shot of a hand", "duration_seconds": 2},
        ],
    })
    assert result["engaged"] is False
    assert result["state"] == "UNVERIFIED"
    assert result["authority"] == "PROPOSED"
    assert result["violations"] == []
    assert result["trace"] == ["UNVERIFIED"]


def test_non_object_document_is_not_computable() -> None:
    for document in (["beats"], "beats", 3, None):
        result = evaluate(document)
        assert result["state"] == "NOT_COMPUTABLE"
        assert result["trace"] == ["UNVERIFIED", "CHECKING_EDGES", "NOT_COMPUTABLE"]
        assert "DOCUMENT_SHAPE_INVALID" in _codes(result)


def test_string_beats_without_causal_fields_stay_quiet() -> None:
    result = evaluate({"beats": ["later", "then"]})
    assert result["engaged"] is False
    assert result["state"] == "UNVERIFIED"


def test_alternating_chain_passes_and_stays_proposed() -> None:
    result = evaluate(_chain(
        _beat("b1"),
        _but("b2"),
        _therefore("b3"),
        _but("b4"),
    ))
    assert result["state"] == "PASSED"
    assert result["authority"] == "PROPOSED"
    assert result["engaged"] is True
    assert result["violations"] == []
    assert result["trace"] == _PASS_TRACE
    assert result["edge_count"] == 3
    assert "FORGE" not in json.dumps(result)


def test_two_therefore_edges_are_under_the_cadence_limit() -> None:
    result = evaluate(_chain(_beat("b1"), _therefore("b2"), _therefore("b3")))
    assert result["state"] == "PASSED"
    assert "CADENCE_FLAT" not in _codes(result)


@pytest.mark.parametrize("bad", [
    1, 1.5, True, False, None, ["THEREFORE"], {"THEREFORE": True},
])
def test_malformed_transition_type_fails_closed(bad: object) -> None:
    result = evaluate(_chain(
        _beat("b1"),
        _beat("b2", transition_type=bad, causal_link="so the door opens"),
    ))
    assert result["state"] == "NOT_COMPUTABLE"
    assert "FIELD_TYPE_INVALID" in _codes(result)
    assert result["trace"][-1] == "NOT_COMPUTABLE"


@pytest.mark.parametrize("bad", [1, None, ["because"], {"text": "because"}])
def test_malformed_causal_link_fails_closed(bad: object) -> None:
    result = evaluate(_chain(
        _beat("b1"),
        _beat("b2", transition_type="THEREFORE", causal_link=bad),
    ))
    assert result["state"] == "NOT_COMPUTABLE"
    assert "FIELD_TYPE_INVALID" in _codes(result)


@pytest.mark.parametrize("token", ["AND_THEN", "and then", "and-then", "AND THEN"])
def test_and_then_is_a_causal_gap(token: str) -> None:
    result = evaluate(_chain(
        _beat("b1"),
        _beat("b2", transition_type=token, causal_link="they leave the yard"),
    ))
    assert result["state"] == "REJECTED"
    assert "CAUSAL_GAP" in _codes(result)
    assert result["trace"] == ["UNVERIFIED", "CHECKING_EDGES", "REJECTED"]


def test_lowercase_therefore_is_canonical_and_unknown_tokens_are_not() -> None:
    passed = evaluate(_chain(
        _beat("b1"),
        _beat(
            "b2",
            transition_type="therefore",
            causal_link="The pressure holds, so the latch gives way.",
        ),
    ))
    unknown = evaluate(_chain(
        _beat("b1"),
        _beat("b2", transition_type="MAYBE", causal_link="so the door opens"),
    ))
    assert passed["state"] == "PASSED"
    assert unknown["state"] == "NOT_COMPUTABLE"
    assert "FIELD_TYPE_INVALID" in _codes(unknown)


def test_missing_and_empty_connectors_are_gaps() -> None:
    missing = evaluate(_chain(_beat("b1"), _beat("b2", transition_type="THEREFORE")))
    empty = evaluate(_chain(
        _beat("b1"),
        _beat("b2", transition_type="  ", causal_link="   "),
    ))
    assert _codes(missing) == ["CAUSAL_GAP"]
    assert _codes(empty) == ["CAUSAL_GAP", "CAUSAL_GAP"]
    assert missing["state"] == "REJECTED"
    assert empty["state"] == "REJECTED"


def test_duplicate_beat_ids_block_before_gap_checks() -> None:
    result = evaluate(_chain(
        _beat("b1"),
        _beat("b1", transition_type="AND_THEN", causal_link="later"),
    ))
    assert result["state"] == "NOT_COMPUTABLE"
    assert "DUPLICATE_BEAT_ID" in _codes(result)
    assert "CAUSAL_GAP" not in _codes(result)


def test_disagreeing_ids_are_invalid() -> None:
    result = evaluate({"beats": [{
        "beat_id": "b1",
        "shot_id": "other",
        "transition_type": "THEREFORE",
        "causal_link": "so the door opens",
    }]})
    assert result["state"] == "NOT_COMPUTABLE"
    assert "BEAT_ID_INVALID" in _codes(result)


def test_montage_group_opts_out_of_the_connector() -> None:
    result = evaluate(_chain(
        _beat("b1", montage_group_id="rain"),
        _beat("b2", montage_group_id="rain"),
    ))
    assert result["state"] == "PASSED"
    assert result["exempt_count"] == 1
    assert result["edge_count"] == 0


def test_different_or_blank_montage_ids_do_not_opt_out() -> None:
    different = evaluate(_chain(
        _beat("b1", montage_group_id="rain"),
        _beat("b2", montage_group_id="sun"),
    ))
    blank = evaluate(_chain(
        _beat("b1", montage_group_id="  "),
        _beat("b2", montage_group_id=""),
    ))
    assert "CAUSAL_GAP" in _codes(different)
    assert "CAUSAL_GAP" in _codes(blank)


def test_non_string_montage_id_fails_closed() -> None:
    result = evaluate(_chain(_beat("b1", montage_group_id=["rain"]), _beat("b2")))
    assert result["state"] == "NOT_COMPUTABLE"
    assert "FIELD_TYPE_INVALID" in _codes(result)


def test_three_therefore_edges_are_flat() -> None:
    result = evaluate(_chain(
        _beat("b1"), _therefore("b2"), _therefore("b3"), _therefore("b4"),
    ))
    assert result["state"] == "REJECTED"
    assert _codes(result) == ["CADENCE_FLAT"]
    assert result["trace"] == [
        "UNVERIFIED", "CHECKING_EDGES", "CHECKING_CADENCE", "REJECTED",
    ]


def test_three_but_edges_are_whiplash() -> None:
    result = evaluate(_chain(_beat("b1"), _but("b2"), _but("b3"), _but("b4")))
    assert result["state"] == "REJECTED"
    assert _codes(result) == ["CADENCE_WHIPLASH"]


def test_montage_does_not_reset_a_therefore_run() -> None:
    result = evaluate(_chain(
        _beat("a"),
        _therefore("b"),
        _therefore("c", montage_group_id="rain"),
        _beat("d", montage_group_id="rain"),
        _therefore("e"),
    ))
    assert result["state"] == "REJECTED"
    assert "CADENCE_FLAT" in _codes(result)


def test_unknown_seam_keys_do_not_conflict() -> None:
    result = evaluate({
        "beats": [
            _beat("b1", cut_seam={"momentum": "carryover", "note": "wide"}),
            _therefore("b2", cut_seam={"momentum": "carryover", "note": "closer"}),
        ],
        "cut_seams": [{
            "source": "b1",
            "target": "b2",
            "momentum": "carryover",
            "note": "other",
        }],
    })
    assert result["state"] == "PASSED"
    clash = evaluate({
        "beats": [_beat("b1"), _therefore("b2", cut_seam={"momentum": "carryover"})],
        "cut_seams": [{"source": "b1", "target": "b2", "momentum": "break", "note": "same"}],
    })
    assert clash["state"] == "NOT_COMPUTABLE"
    assert "CUT_SEAM_CONTRADICTION" in _codes(clash)


def test_label_only_link_with_and_then_is_weak() -> None:
    result = evaluate(_chain(
        _beat("b1", text=""),
        _beat("b2", text="", transition_type="THEREFORE", causal_link="THEREFORE AND_THEN"),
    ))
    assert result["state"] == "REJECTED"
    assert _codes(result) == ["WEAK_CAUSAL_READ"]


def test_therefore_grounding_and_carryover_seam_pass() -> None:
    result = evaluate(_chain(
        _beat("b1", produces_state="latch_open"),
        _therefore(
            "b2",
            consumes_state="latch_open",
            cut_seam={"momentum": "consequence"},
        ),
    ))
    assert result["state"] == "PASSED"
    assert result["trace"] == _PASS_TRACE


def test_but_can_collide_with_a_produced_state() -> None:
    result = evaluate(_chain(
        _beat("b1", produces_state="alarm"),
        _but("b2", collides_with="alarm", cut_seam={"audio_cue_turn": True}),
    ))
    assert result["state"] == "PASSED"


@pytest.mark.parametrize("seam", [
    {"momentum": "carryover"},
    {"momentum": "consequence"},
    {"consequence_carryover": True},
])
def test_therefore_seam_carryover(seam: dict[str, object]) -> None:
    result = evaluate(_chain(_beat("b1"), _therefore("b2", cut_seam=seam)))
    assert result["state"] == "PASSED"


@pytest.mark.parametrize("seam", [
    {"equilibrium_break": True},
    {"framing_turn": True},
    {"eyeline_turn": True},
    {"audio_cue_turn": True},
    {"momentum": "break"},
])
def test_but_seam_break(seam: dict[str, object]) -> None:
    result = evaluate(_chain(_beat("b1"), _but("b2", cut_seam=seam)))
    assert result["state"] == "PASSED"


def test_seam_misalignment_rejects_at_grounding() -> None:
    therefore = evaluate(_chain(
        _beat("b1"),
        _therefore("b2", cut_seam={"eyeline_turn": True}),
    ))
    but = evaluate(_chain(
        _beat("b1"),
        _but("b2", cut_seam={"momentum": "carryover"}),
    ))
    assert therefore["state"] == "REJECTED"
    assert but["state"] == "REJECTED"
    assert _codes(therefore) == ["CUT_SEAM_MISALIGN"]
    assert therefore["trace"][-2:] == ["CHECKING_GROUNDING", "REJECTED"]


def test_contradictory_seam_is_not_computable() -> None:
    result = evaluate(_chain(
        _beat("b1"),
        _therefore("b2", cut_seam={"momentum": "carryover", "framing_turn": True}),
    ))
    assert result["state"] == "NOT_COMPUTABLE"
    assert "CUT_SEAM_CONTRADICTION" in _codes(result)
    assert result["trace"][-2:] == ["CHECKING_GROUNDING", "NOT_COMPUTABLE"]


def test_malformed_state_and_seam_types_fail_closed() -> None:
    cases: list[dict[str, object]] = [
        {"produces_state": 1},
        {"produces_state": {"door": True}},
        {"produces_state": ["key", 2]},
        {"produces_state": ""},
        {"active_goal": True},
        {"cut_seam": "carryover"},
        {"cut_seam": {}},
        {"cut_seam": {"momentum": 1}},
        {"cut_seam": {"eyeline_turn": "yes"}},
        {"text": 12},
    ]
    for extra in cases:
        result = evaluate(_chain(_beat("b1", **extra), _therefore("b2")))
        assert result["state"] == "NOT_COMPUTABLE", extra
        assert "FIELD_TYPE_INVALID" in _codes(result)


def test_missing_and_contradictory_grounding() -> None:
    missing = evaluate(_chain(
        _beat("b1", produces_state="latch_open"),
        _therefore("b2"),
    ))
    foreign = evaluate(_chain(
        _beat("b1", produces_state="latch_open"),
        _therefore("b2", consumes_state="other"),
    ))
    but_missing = evaluate(_chain(
        _beat("b1", active_goal="open_door"),
        _but("b2"),
    ))
    collided = evaluate(_chain(
        _beat("b1", produces_state="latch_open"),
        _therefore("b2", consumes_state="latch_open", collides_with="open_door"),
    ))
    assert _codes(missing) == ["GROUNDING_MISSING"]
    assert _codes(foreign) == ["GROUNDING_CONTRADICTION"]
    assert _codes(but_missing) == ["GROUNDING_MISSING"]
    assert "GROUNDING_CONTRADICTION" in _codes(collided)
    assert missing["state"] == "REJECTED"


def test_edge_record_can_carry_the_connector() -> None:
    result = evaluate({
        "shots": [
            {"shot_id": "s1", "text": "A figure waits in the hall."},
            {"shot_id": "s2", "text": "The door opens."},
        ],
        "causal_edges": [{
            "source": "s1",
            "target": "s2",
            "transition_type": "THEREFORE",
            "causal_link": "She uses the key, so the door opens.",
        }],
    })
    assert result["state"] == "PASSED"


def test_conflicting_edge_record_is_not_computable() -> None:
    result = evaluate({
        "frames": [
            {"frame_id": "f1", "text": "A figure waits in the hall."},
            _therefore("f2"),
        ],
        "causal_edges": [{
            "source": "f1",
            "target": "f2",
            "transition_type": "BUT",
            "causal_link": "She tries the latch, but the latch stays shut.",
        }],
    })
    assert result["state"] == "NOT_COMPUTABLE"
    assert "EDGE_CONFLICT" in _codes(result)


def test_dangling_and_repeated_edges_conflict() -> None:
    dangling = evaluate({
        "beats": [_beat("b1"), _therefore("b2")],
        "causal_edges": [{
            "source": "b1",
            "target": "missing",
            "transition_type": "THEREFORE",
            "causal_link": "so the door opens",
        }],
    })
    repeated = evaluate({
        "beats": [_beat("b1"), _beat("b2")],
        "causal_edges": [
            {
                "source": "b1",
                "target": "b2",
                "transition_type": "THEREFORE",
                "causal_link": "so the door opens",
            },
            {
                "source": "b1",
                "target": "b2",
                "transition_type": "THEREFORE",
                "causal_link": "so the door opens",
            },
        ],
    })
    assert "EDGE_CONFLICT" in _codes(dangling)
    assert "EDGE_CONFLICT" in _codes(repeated)
    assert dangling["state"] == "NOT_COMPUTABLE"


def test_state_lists_that_disagree_block_at_grounding() -> None:
    result = evaluate({
        "beats": [
            _beat("b1", produces_state="latch_open"),
            _therefore("b2", consumes_state="latch_open"),
        ],
        "causal_edges": [{
            "source": "b1",
            "target": "b2",
            "transition_type": "THEREFORE",
            "causal_link": "The pressure holds, so the latch gives way.",
            "produces_state": "other",
        }],
    })
    assert result["state"] == "NOT_COMPUTABLE"
    assert "EDGE_CONFLICT" in _codes(result)
    assert result["trace"][-2:] == ["CHECKING_GROUNDING", "NOT_COMPUTABLE"]

