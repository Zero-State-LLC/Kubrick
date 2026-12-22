"""Shot-tag automaton and soft temporal order, with no visual-model call."""

from __future__ import annotations

import pytest

from kubrick.symbolic_eval.automaton import verify_progression

STAGES = (
    "observed_form",
    "association",
    "recurrence_under_pressure",
    "mutation",
    "convergence_with_choice",
    "residue",
)


def _shot(index: int, stage: str, motif: str = "badge") -> dict[str, str]:
    return {
        "shot_id": f"s{index}",
        "timestamp": f"00:00:{index:02d}",
        "motif_id": motif,
        "stage": stage,
    }


def _track(stages: tuple[str, ...] | list[str], motif: str = "badge") -> list[dict[str, str]]:
    return [_shot(index + 1, stage, motif) for index, stage in enumerate(stages)]


def test_full_progression_is_clear_and_records_no_visual_call() -> None:
    report = verify_progression(_track(STAGES), sequence_complete=True)
    assert report["status"] == "CLEAR"
    assert report["violations"] == []
    assert report["gaps"] == []
    assert report["vlm_calls"] == 0
    assert report["satisfaction"] == pytest.approx(1.0)
    formulas = {row["id"]: row["satisfaction"] for row in report["formulas"]}
    assert set(formulas) == {"ordered_progression", "predecessor_seen", "eventually_residue"}
    assert formulas["ordered_progression"] == pytest.approx(1.0)
    assert formulas["eventually_residue"] == pytest.approx(1.0)


def test_repeated_stage_is_legal() -> None:
    stages = ["observed_form", "observed_form", *STAGES[1:]]
    report = verify_progression(_track(stages), sequence_complete=True)
    assert report["status"] == "CLEAR"
    assert report["violations"] == []


def test_skip_names_the_shot_and_timestamp() -> None:
    stages = [
        "observed_form",
        "association",
        "mutation",
        "convergence_with_choice",
        "residue",
    ]
    report = verify_progression(_track(stages), sequence_complete=True)
    assert report["status"] == "VIOLATION"
    assert report["vlm_calls"] == 0
    skip = next(row for row in report["violations"] if row["code"] == "STAGE_SKIP")
    assert skip["shot_id"] == "s3"
    assert skip["timestamp"] == "00:00:03"
    assert skip["track_id"] == "badge"
    assert skip["formula"] == "ordered_progression"
    formulas = {row["id"]: row["satisfaction"] for row in report["formulas"]}
    # The illegal mutation is not adopted, so the later tags are further skips.
    assert formulas["ordered_progression"] == pytest.approx(1 - (3 / 5))
    assert formulas["predecessor_seen"] == formulas["ordered_progression"]
    assert formulas["eventually_residue"] == pytest.approx(0.0)
    assert report["satisfaction"] == pytest.approx(0.0)


def test_regression_does_not_rewind_the_accepted_stage() -> None:
    shots = [
        _shot(1, "observed_form"),
        _shot(2, "association"),
        _shot(3, "observed_form"),
        _shot(4, "recurrence_under_pressure"),
    ]
    report = verify_progression(shots, sequence_complete=False)
    assert report["status"] == "VIOLATION"
    codes = [row["code"] for row in report["violations"]]
    assert codes == ["STAGE_REGRESSION"]
    assert report["violations"][0]["shot_id"] == "s3"
    assert report["gaps"] == []


def test_open_sequence_is_incomplete_not_a_hard_failure() -> None:
    report = verify_progression(_track(STAGES[:2]), sequence_complete=False)
    assert report["status"] == "INCOMPLETE"
    assert report["violations"] == []
    assert any(row["code"] == "PROGRESSION_OPEN" for row in report["gaps"])
    formulas = {row["id"]: row["satisfaction"] for row in report["formulas"]}
    assert formulas["eventually_residue"] == pytest.approx(2 / 6)
    assert report["satisfaction"] == pytest.approx(2 / 6)


def test_finished_sequence_without_residue_is_a_violation() -> None:
    report = verify_progression(_track(STAGES[:5]), sequence_complete=True)
    assert report["status"] == "VIOLATION"
    missing = next(row for row in report["violations"] if row["code"] == "MISSING_RESIDUE")
    assert missing["shot_id"] == "s5"
    assert missing["formula"] == "eventually_residue"
    assert missing["timestamp"] == "00:00:05"


def test_unknown_stage_is_incomplete() -> None:
    report = verify_progression(_track(("observed_form", "icon")), sequence_complete=False)
    assert report["status"] == "INCOMPLETE"
    assert report["violations"] == []
    assert any(row["code"] == "UNKNOWN_STAGE" for row in report["gaps"])


def test_missing_shot_id_is_incomplete() -> None:
    shots = _track(("observed_form",))
    shots[0]["shot_id"] = "  "
    report = verify_progression(shots, sequence_complete=False)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "UNGROUNDED_SHOT" for row in report["gaps"])


def test_one_skipping_motif_fails_the_packet() -> None:
    shots = _track(STAGES, "badge") + _track(
        ("observed_form", "mutation"),
        "crown",
    )
    report = verify_progression(shots, sequence_complete=True)
    assert report["status"] == "VIOLATION"
    assert any(row["track_id"] == "crown" and row["code"] == "STAGE_SKIP" for row in report["violations"])


def test_input_order_does_not_override_timestamps() -> None:
    forward = verify_progression(_track(STAGES), sequence_complete=True)
    backward = verify_progression(list(reversed(_track(STAGES))), sequence_complete=True)
    assert backward["status"] == forward["status"] == "CLEAR"
    assert backward["satisfaction"] == forward["satisfaction"]


def test_empty_packet_is_incomplete() -> None:
    report = verify_progression([], sequence_complete=True)
    assert report["status"] == "INCOMPLETE"
    assert report["vlm_calls"] == 0
    assert any(row["code"] == "NO_SHOTS" for row in report["gaps"])
