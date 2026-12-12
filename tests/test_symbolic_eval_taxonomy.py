"""Three-level cinematography rubric with a closed seven-dimension vocabulary."""

from __future__ import annotations

from kubrick.symbolic_eval.taxonomy import CRITERIA, DIMENSIONS, evaluate_taxonomy

from symbolic_packets import cloned


def _cinema() -> dict[str, object]:
    packet = cloned()
    cinema = packet["cinematography"]
    assert isinstance(cinema, dict)
    return cinema


def test_criteria_cover_exactly_the_seven_dimensions() -> None:
    assert tuple(CRITERIA) == DIMENSIONS
    assert DIMENSIONS == (
        "shot_scale",
        "angle",
        "composition",
        "camera_movement",
        "lighting",
        "color",
        "focal_length",
    )
    for text in CRITERIA.values():
        assert "Exactly one token" in text
        assert "NOT_COMPUTABLE" in text


def test_clear_packet_passes_all_three_levels() -> None:
    report = evaluate_taxonomy(_cinema())
    assert report["status"] == "CLEAR"
    assert report["vlm_calls"] == 0
    levels = report["levels"]
    assert isinstance(levels, dict)
    assert set(levels) == {"within_shot", "cross_shot", "sequence_trajectory"}
    assert all(level["status"] == "CLEAR" for level in levels.values())


def test_unknown_token_is_not_computable() -> None:
    cinema = _cinema()
    shots = cinema["shots"]
    assert isinstance(shots, list)
    first = shots[0]
    assert isinstance(first, dict)
    dimensions = first["dimensions"]
    assert isinstance(dimensions, dict)
    dimensions["shot_scale"] = "close-up"
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "UNKNOWN_DIMENSION_VALUE" for row in report["gaps"])


def test_broken_hold_is_a_contradiction() -> None:
    cinema = _cinema()
    shots = cinema["shots"]
    assert isinstance(shots, list)
    second = shots[1]
    assert isinstance(second, dict)
    dimensions = second["dimensions"]
    assert isinstance(dimensions, dict)
    dimensions["angle"] = "low"
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "VIOLATION"
    row = next(item for item in report["violations"] if item["code"] == "DIMENSION_CONTRADICTION")
    assert row["shot_id"] == "s2"
    assert row["formula"] == "cross_shot"


def test_change_without_a_reason_is_incomplete() -> None:
    cinema = _cinema()
    shots = cinema["shots"]
    assert isinstance(shots, list)
    third = shots[2]
    assert isinstance(third, dict)
    continuity = third["continuity"]
    assert isinstance(continuity, list)
    link = continuity[0]
    assert isinstance(link, dict)
    link["reason"] = ""
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "MISSING_CHANGE_REASON" for row in report["gaps"])


def test_widen_that_tightens_is_a_trajectory_contradiction() -> None:
    cinema = _cinema()
    trajectory = cinema["trajectory"]
    assert isinstance(trajectory, list)
    claim = trajectory[0]
    assert isinstance(claim, dict)
    claim["direction"] = "widen"
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "TRAJECTORY_CONTRADICTION" for row in report["violations"])
    assert report["violations"][0]["formula"] == "sequence_trajectory"


def test_trajectory_mapping_is_incomplete() -> None:
    cinema = _cinema()
    cinema["trajectory"] = {"dimension": "shot_scale", "direction": "widen"}
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "TRAJECTORY_MALFORMED" for row in report["gaps"])
    levels = report["levels"]
    assert isinstance(levels, dict)
    sequence = levels["sequence_trajectory"]
    assert isinstance(sequence, dict)
    assert sequence["status"] == "INCOMPLETE"


def test_trajectory_entry_that_is_not_a_record_is_incomplete() -> None:
    cinema = _cinema()
    cinema["trajectory"] = ["shot_scale"]
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "TRAJECTORY_MALFORMED" for row in report["gaps"])


def test_continuity_mapping_is_incomplete() -> None:
    cinema = _cinema()
    shots = cinema["shots"]
    assert isinstance(shots, list)
    first = shots[0]
    assert isinstance(first, dict)
    first["continuity"] = {"against": "s2", "dimension": "angle", "relation": "hold"}
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "CONTINUITY_MALFORMED" for row in report["gaps"])
    levels = report["levels"]
    assert isinstance(levels, dict)
    cross = levels["cross_shot"]
    assert isinstance(cross, dict)
    assert cross["status"] == "INCOMPLETE"


def test_continuity_entry_that_is_not_a_record_is_incomplete() -> None:
    cinema = _cinema()
    shots = cinema["shots"]
    assert isinstance(shots, list)
    first = shots[0]
    assert isinstance(first, dict)
    first["continuity"] = ["hold"]
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "CONTINUITY_MALFORMED" for row in report["gaps"])


def test_tighten_on_lighting_is_not_computable() -> None:
    cinema = _cinema()
    trajectory = cinema["trajectory"]
    assert isinstance(trajectory, list)
    claim = trajectory[0]
    assert isinstance(claim, dict)
    claim["dimension"] = "lighting"
    report = evaluate_taxonomy(cinema)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "UNSUPPORTED_TRAJECTORY" for row in report["gaps"])
