"""Retrieval shares selection and storage while preserving both wire formats."""

import json
import sys
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from kubrick.corpus import retrieve_symbolic_patterns as base
from kubrick.corpus import retrieve_symbolic_patterns_registry as registry
from kubrick.runtime.provenance import HARD_FAIL_COLLISIONS


def test_selection_and_storage_contracts(tmp_path, monkeypatch):
    monkeypatch.setenv("KUBRICK_PROJECT_DIR", str(tmp_path))
    brief = {"dramatic_problem": "threshold", "day": date(2026, 12, 11)}
    ledger = base.ledger_snapshot(brief)
    candidate = {"pattern_id": "A", "score_components": {"dramatic_fit": 0.3}, "total_score": 0.8}
    blocked = dict(
        candidate,
        pattern_id="B",
        total_score=0,
        collisions=[{"type": t} for t in sorted(HARD_FAIL_COLLISIONS)],
    )
    ranked = [candidate, blocked]
    basic = base.build_receipt(brief, ranked, ledger)
    routed = registry.build_receipt(brief, ranked, ledger, ["r"], {"r": {"A"}})
    first, second = (item["retrieval_receipt"] for item in (basic, routed))
    assert first["request_hash"] != second["request_hash"]
    assert first["rejected_patterns"] == [
        {"pattern_id": "B", "reason": ", ".join(sorted(HARD_FAIL_COLLISIONS))}
    ]
    assert "rejected_patterns" not in second
    assert second["matched_registry_routes"] == ["r"]
    for key in (
        "selected_primary_grammar",
        "selected_supporting_grammars",
        "ranked_patterns",
        "confidence",
        "status",
        "reason_vector",
    ):
        assert first[key] == second[key]
    for mode, payload, folder, prefix in (
        (base, basic, "cache", "receipt-"),
        (registry, routed, "cache-registry", "receipt-registry-"),
    ):
        cache, log = mode.persist(payload)
        assert cache.parent.name == folder
        assert log.name.startswith(prefix + payload["retrieval_receipt"]["request_hash"])
        assert cache.read_bytes() == log.read_bytes()
        assert json.loads(log.read_text())["retrieval_receipt"]["brief"]["day"] == "2026-12-11"
