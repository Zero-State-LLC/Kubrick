"""Explain continuity dependencies and rank human review work without selecting a take."""

from typing import Any

from kubrick.runtime.runtime_identity import value_digest


def link_evidence(rows, links):
    """Carry observed revisions across the authored DAG, including non-adjacent shots."""
    by_id: dict[str, dict[str, Any]] = {}
    ancestors: dict[str, set[str]] = {}
    for row in rows:
        name = row["shot_id"]
        if name in by_id:
            raise ValueError(f"duplicate review shot {name}")
        scope = links.get(name, {})
        parents = scope.get("depends_on", list(row["expected"].get("prior_state", {})))
        if any(parent not in by_id for parent in parents):
            raise ValueError(f"{name} references an unknown or later shot")
        ancestors[name] = set(parents)
        row["continuity"] = {
            "scope": scope,
            "sources": [
                {
                    "shot_id": p,
                    "review_revision": by_id[p]["review_revision"],
                    "decision": by_id[p]["decision"],
                }
                for p in parents
            ],
            "recheck_if_changed": [],
        }
        for parent in parents:
            ancestors[name].update(ancestors[parent])
        for prior in by_id:
            if prior in ancestors[name]:
                by_id[prior]["continuity"]["recheck_if_changed"].append(name)
        binding = {k: v for k, v in scope.items() if k != "regeneration_credits"}
        if parents or binding:
            row["review_revision"] = value_digest(
                [row["review_revision"], binding, row["continuity"]["sources"]]
            )
        by_id[name] = row


def repair_queue(rows):
    """Prioritize wider impact, then verified repairs and lower known regeneration cost."""
    queue = []
    for row in rows:
        if row["decision"] == "proceed" and not row.get("needs_recheck"):
            continue
        continuity = row["continuity"]
        scope = continuity["scope"]
        held = bool(row["evidence_gaps"] or row.get("needs_recheck"))
        options = list(dict.fromkeys(i.get("action", "review_hold") for i in row["issues"]))
        queue.append(
            {
                "shot_id": row["shot_id"],
                "authority": "PROPOSED",
                "state": "verify" if held else "repair",
                "options": ["review_hold"] if held else options,
                "reason": row["reason"]
                if not row.get("needs_recheck")
                else ["Evidence changed after the editor decision. Recheck this shot."],
                "recheck_if_changed": continuity["recheck_if_changed"],
                "regeneration_credits": scope.get("regeneration_credits"),
                "billing": "INFERRED"
                if scope.get("regeneration_credits") is not None
                else "NOT_COMPUTABLE",
            }
        )
    return sorted(
        queue,
        key=lambda task: (
            -len(task["recheck_if_changed"]),
            task["state"] == "verify",
            task["regeneration_credits"] is None,
            task["regeneration_credits"] or 0,
        ),
    )
