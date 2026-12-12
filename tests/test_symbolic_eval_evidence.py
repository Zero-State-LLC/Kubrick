"""Evidence staging: claims, ablation, pressure, and the cliche guard."""

from __future__ import annotations

from kubrick.symbolic_eval.blind import check_blind_reader
from kubrick.symbolic_eval.evidence import check_evidence

from symbolic_packets import cloned


def _claim() -> dict[str, object]:
    packet = cloned()
    claims = packet["claims"]
    assert isinstance(claims, list)
    claim = claims[0]
    assert isinstance(claim, dict)
    return claim


def test_grounded_claim_is_clear_without_a_visual_call() -> None:
    report = check_evidence([_claim()])
    assert report["status"] == "CLEAR"
    assert report["violations"] == []
    assert report["vlm_calls"] == 0


def test_association_without_observed_form_fails_before_the_claim_is_used() -> None:
    claim = _claim()
    claim["evidence"] = []
    claim["prose"] = "cracked badge changes hands at the doorway"
    report = check_evidence([claim])
    assert report["status"] == "VIOLATION"
    assert [row["code"] for row in report["violations"]] == ["EVIDENCE_BEFORE_CLAIM"]
    assert report["violations"][0]["track_id"] == "c1"


def test_prose_only_tokens_collapse_under_ablation() -> None:
    claim = _claim()
    claim["association"] = "hidden authority transfers through silence"
    report = check_evidence([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "ABLATION_COLLAPSE" for row in report["violations"])


def test_negated_observation_contradicts_the_claim() -> None:
    claim = _claim()
    claim["association"] = "badge at the doorway"
    claim["evidence"] = [
        {"shot_id": "s2", "timestamp": "00:00:12", "observed_form": "no badge at the doorway"}
    ]
    claim["text_stripped_observation"] = "no badge at the doorway"
    report = check_evidence([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "ABLATION_CONTRADICTION" for row in report["violations"])
    assert not any(row["code"] == "ABLATION_COLLAPSE" for row in report["violations"])


def test_static_object_without_action_or_pressure_is_decoration() -> None:
    claim = _claim()
    claim["action"] = ""
    claim["pressure"] = ""
    report = check_evidence([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "STATIC_DECORATION" for row in report["violations"])


def test_action_that_misses_the_observed_form_is_ungrounded() -> None:
    claim = _claim()
    claim["action"] = "walks into the desert"
    report = check_evidence([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "ACTION_UNGROUNDED" for row in report["violations"])


def test_closure_verb_is_a_decorative_explanation() -> None:
    claim = _claim()
    claim["association"] = "the badge symbolizes the doorway"
    report = check_evidence([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "DECORATIVE_EXPLANATION" for row in report["violations"])


def test_high_prevalence_without_mutation_is_a_cliche() -> None:
    claim = _claim()
    claim["prevalence"] = "high"
    claim["recurrence_count"] = 1
    claim["mutation"] = "unchanged"
    report = check_evidence([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "DECORATIVE_CLICHE" for row in report["violations"])


def test_high_prevalence_with_mutation_is_not_a_cliche() -> None:
    claim = _claim()
    claim["prevalence"] = "high"
    claim["recurrence_count"] = 3
    claim["mutation"] = "ownership and function transfer"
    report = check_evidence([claim])
    assert report["status"] == "CLEAR"


def test_unknown_prevalence_is_incomplete() -> None:
    claim = _claim()
    claim["prevalence"] = ""
    report = check_evidence([claim])
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "CLICHE_PREVALENCE_UNKNOWN" for row in report["gaps"])


def test_convergence_without_a_choice_is_ungrounded() -> None:
    claim = _claim()
    claim["choice"] = ""
    report = check_evidence([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "CHOICE_UNGROUNDED" for row in report["violations"])


def test_residue_in_the_frame_is_recoverable_without_hints() -> None:
    report = check_blind_reader([_claim()])
    assert report["status"] == "CLEAR"
    assert report["vlm_calls"] == 0


def test_hint_only_residue_fails_the_blind_reader() -> None:
    claim = _claim()
    claim["residue"] = "freedom"
    claim["hints"] = ["the badge means freedom"]
    report = check_blind_reader([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "BLIND_HINT_REQUIRED" for row in report["violations"])


def test_negated_residue_contradicts_the_observed_form() -> None:
    claim = _claim()
    claim["residue"] = "no crack remains"
    report = check_blind_reader([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "BLIND_CONTRADICTION" for row in report["violations"])
    assert not any(row["code"] == "BLIND_UNRECOVERABLE" for row in report["violations"])


def test_concept_word_absent_from_the_frame_is_unrecoverable() -> None:
    claim = _claim()
    claim["residue"] = "freedom"
    claim["hints"] = []
    report = check_blind_reader([claim])
    assert report["status"] == "VIOLATION"
    assert any(row["code"] == "BLIND_UNRECOVERABLE" for row in report["violations"])
