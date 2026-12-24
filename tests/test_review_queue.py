"""Independent shots keep their evidence when another dependency changes."""

import pytest

from kubrick.plan.review_queue import link_evidence, repair_queue


def rows():
    return [
        {"shot_id": shot, "decision": "repair", "review_revision": shot,
         "expected": {}, "issues": [{"action": "reboard"}], "reason": ["framing"],
         "evidence_gaps": []}
        for shot in "abcd"
    ]


def test_dependency_scope_and_priority():
    source = rows()
    graph = {
        "a": {"depends_on": [], "regeneration_credits": 90},
        "b": {"depends_on": [], "regeneration_credits": 5},
        "c": {"depends_on": ["a"]},
        "d": {"depends_on": ["c"], "regeneration_credits": 4},
    }
    link_evidence(source, graph)
    assert source[0]["continuity"]["recheck_if_changed"] == ["c", "d"]
    assert source[1]["continuity"]["recheck_if_changed"] == []
    ranked = repair_queue(source)
    assert [r["shot_id"] for r in ranked] == ["a", "c", "d", "b"]
    assert ranked[1]["billing"] == "NOT_COMPUTABLE"
    assert all(r["authority"] == "PROPOSED" for r in ranked)
    updated = rows()
    updated[0]["review_revision"] = "new observation"
    graph["b"]["regeneration_credits"] = 7
    link_evidence(updated, graph)
    assert [r["shot_id"] for r, old in zip(updated, source)
            if r["review_revision"] != old["review_revision"]] == ["a", "c", "d"]


def test_ambiguous_evidence_and_invalid_dependencies():
    source = rows()
    with pytest.raises(ValueError, match="later"):
        link_evidence(source, {"a": {"depends_on": ["c"]}})
    source[0]["evidence_gaps"].append({"status": "ambiguous"})
    link_evidence(source, {})
    task = next(t for t in repair_queue(source) if t["shot_id"] == "a")
    assert task["state"] == "verify" and task["options"] == ["review_hold"]
