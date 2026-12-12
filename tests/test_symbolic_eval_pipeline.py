"""Pipeline follows the lifecycle and never calls a visual model."""

from __future__ import annotations

import ast

from kubrick.symbolic_eval.pipeline import evaluate

from symbolic_packets import ROOT, cloned, load_packet

PACKAGE = ROOT / "src" / "kubrick" / "symbolic_eval"
FORBIDDEN = {"torch", "transformers", "openai", "requests", "httpx", "urllib", "http"}


def _codes(report: dict[str, object], section: str) -> list[str]:
    block = report[section]
    assert isinstance(block, dict)
    rows = block["violations"]
    assert isinstance(rows, list)
    return [row["code"] for row in rows if isinstance(row, dict)]


def test_clear_fixture_verifies_and_stays_proposed() -> None:
    report = evaluate(load_packet())
    assert report["status"] == "VERIFIED"
    assert report["state"] == "VERIFIED"
    assert report["authority"] == "PROPOSED"
    assert report["vlm_calls"] == 0
    assert report["schema_version"] == "1.0.0"
    transitions = report["transitions"]
    assert isinstance(transitions, list)
    assert [row["event"] for row in transitions] == [
        "BEGIN",
        "AUTOMATON_CLEAR",
        "EVIDENCE_CLEAR",
        "BLIND_RECOVERABLE",
        "LEDGER_CLEAR",
    ]
    assert all(row["accepted"] is True for row in transitions)
    assert report == evaluate(load_packet())


def test_stage_skip_rejects_before_evidence() -> None:
    report = evaluate(load_packet("stage-skip.yaml"))
    assert report["status"] == "REJECTED"
    assert report["authority"] == "PROPOSED"
    assert report["vlm_calls"] == 0
    assert "STAGE_SKIP" in _codes(report, "automaton")
    for section in ("evidence", "blind_reader", "forgetting", "taxonomy"):
        block = report[section]
        assert isinstance(block, dict)
        assert block["status"] == "NOT_RUN"
        assert block["vlm_calls"] == 0


def test_open_sequence_is_not_computable() -> None:
    packet = cloned()
    shots = packet["shots"]
    assert isinstance(shots, list)
    packet["shots"] = shots[:2]
    packet["sequence_complete"] = False
    report = evaluate(packet)
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["state"] == "NOT_COMPUTABLE"
    assert report["authority"] == "PROPOSED"
    evidence = report["evidence"]
    assert isinstance(evidence, dict)
    assert evidence["status"] == "NOT_RUN"


def test_hint_residue_rejects_after_evidence_and_skips_the_ledger() -> None:
    packet = cloned()
    claims = packet["claims"]
    assert isinstance(claims, list)
    claim = claims[0]
    assert isinstance(claim, dict)
    claim["residue"] = "freedom"
    claim["hints"] = ["the badge means freedom"]
    report = evaluate(packet)
    assert report["status"] == "REJECTED"
    assert "BLIND_HINT_REQUIRED" in _codes(report, "blind_reader")
    forgetting = report["forgetting"]
    assert isinstance(forgetting, dict)
    assert forgetting["status"] == "NOT_RUN"


def test_silent_forgetting_rejects_at_the_ledger() -> None:
    packet = cloned()
    ledger = packet["ledger"]
    assert isinstance(ledger, dict)
    entries = ledger["entries"]
    assert isinstance(entries, list)
    del entries[1]
    report = evaluate(packet)
    assert report["status"] == "REJECTED"
    assert report["state"] == "REJECTED"
    assert "SILENT_FORGETTING" in _codes(report, "forgetting")


def test_missing_provenance_is_not_computable() -> None:
    packet = cloned()
    ledger = packet["ledger"]
    assert isinstance(ledger, dict)
    entries = ledger["entries"]
    assert isinstance(entries, list)
    first = entries[0]
    assert isinstance(first, dict)
    first["provenance_ref"] = ""
    report = evaluate(packet)
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["authority"] == "PROPOSED"
    forgetting = report["forgetting"]
    assert isinstance(forgetting, dict)
    gaps = forgetting["gaps"]
    assert isinstance(gaps, list)
    assert any(isinstance(row, dict) and row["code"] == "MISSING_PROVENANCE" for row in gaps)
    assert "SILENT_FORGETTING" not in _codes(report, "forgetting")


def test_negated_residue_rejects_before_the_ledger() -> None:
    packet = cloned()
    claims = packet["claims"]
    assert isinstance(claims, list)
    claim = claims[0]
    assert isinstance(claim, dict)
    claim["residue"] = "no crack remains"
    report = evaluate(packet)
    assert report["status"] == "REJECTED"
    assert "BLIND_CONTRADICTION" in _codes(report, "blind_reader")
    forgetting = report["forgetting"]
    assert isinstance(forgetting, dict)
    assert forgetting["status"] == "NOT_RUN"


def test_malformed_trajectory_is_not_computable() -> None:
    packet = cloned()
    cinema = packet["cinematography"]
    assert isinstance(cinema, dict)
    cinema["trajectory"] = {"dimension": "shot_scale", "direction": "widen"}
    report = evaluate(packet)
    assert report["status"] == "NOT_COMPUTABLE"
    taxonomy = report["taxonomy"]
    assert isinstance(taxonomy, dict)
    gaps = taxonomy["gaps"]
    assert isinstance(gaps, list)
    assert any(isinstance(row, dict) and row["code"] == "TRAJECTORY_MALFORMED" for row in gaps)
    blind = report["blind_reader"]
    assert isinstance(blind, dict)
    assert blind["status"] == "NOT_RUN"


def test_taxonomy_contradiction_rejects_during_evidence() -> None:
    packet = cloned()
    cinema = packet["cinematography"]
    assert isinstance(cinema, dict)
    shots = cinema["shots"]
    assert isinstance(shots, list)
    second = shots[1]
    assert isinstance(second, dict)
    dimensions = second["dimensions"]
    assert isinstance(dimensions, dict)
    dimensions["angle"] = "low"
    report = evaluate(packet)
    assert report["status"] == "REJECTED"
    assert "DIMENSION_CONTRADICTION" in _codes(report, "taxonomy")
    blind = report["blind_reader"]
    assert isinstance(blind, dict)
    assert blind["status"] == "NOT_RUN"


def test_invalid_packet_is_not_computable() -> None:
    report = evaluate(["not", "a", "packet"])
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["authority"] == "PROPOSED"
    assert report["vlm_calls"] == 0


def test_hermes_eval_fixtures_pass_without_a_visual_call() -> None:
    from kubrick.symbolic_eval.hermes_cases import symbolic_interpretation_cases

    results = symbolic_interpretation_cases(ROOT)
    assert [row["name"] for row in results] == [
        "symbolic_eval_clear",
        "symbolic_eval_stage_skip",
    ]
    assert [row["status"] for row in results] == ["PASS", "PASS"]


def test_package_does_not_import_a_visual_or_network_client() -> None:
    for path in sorted(PACKAGE.glob("*.py")):
        tree = ast.parse(path.read_text(encoding="utf-8"))
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                names = [alias.name.split(".", 1)[0] for alias in node.names]
            elif isinstance(node, ast.ImportFrom):
                names = [(node.module or "").split(".", 1)[0]]
            else:
                continue
            assert FORBIDDEN.isdisjoint(names), path.name
