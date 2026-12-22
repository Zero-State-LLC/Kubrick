"""Evidence before association: ablation, pressure, and the cliche guard.

Prevalence and closure verbs are the cliche signals. There is no icon table.
"""

from __future__ import annotations

import re
from collections.abc import Mapping

from kubrick.runtime.value_coerce import as_mapping
from kubrick.runtime.value_coerce import as_text as text_of
from kubrick.symbolic_eval.common import (
    content_tokens,
    contradicted,
    negated_words,
    section,
    shares,
    status_of,
    token_bag,
    token_supported,
    violation,
)

_CLOSURE = re.compile(
    r"\b(?:symbolizes|symbolises|represents|means)\b|\bstands for\b|\btrue meaning\b",
    re.IGNORECASE,
)
_EMPTY_MUTATION = frozenset({"", "none", "unchanged", "same"})


def _grounded(claim: Mapping[str, object]) -> list[Mapping[str, object]]:
    evidence = claim.get("evidence")
    if not isinstance(evidence, list):
        return []
    found: list[Mapping[str, object]] = []
    for item in evidence:
        row = as_mapping(item)
        if row is None:
            continue
        if text_of(row.get("shot_id")) and text_of(row.get("observed_form")):
            found.append(row)
    return found


def _visual_text(claim: Mapping[str, object], evidence: list[Mapping[str, object]]) -> str:
    parts = [text_of(row.get("observed_form")) for row in evidence]
    parts.append(text_of(claim.get("text_stripped_observation")))
    return " ".join(part for part in parts if part)


def _locate(evidence: list[Mapping[str, object]]) -> tuple[str, str]:
    if not evidence:
        return "", ""
    return text_of(evidence[0].get("shot_id")), text_of(evidence[0].get("timestamp"))


def _claim_tokens(association: str) -> list[str]:
    return content_tokens(_CLOSURE.sub(" ", association))


def _check_claim(claim: Mapping[str, object]) -> tuple[list[dict[str, str]], list[dict[str, str]]]:
    violations: list[dict[str, str]] = []
    gaps: list[dict[str, str]] = []
    track = text_of(claim.get("claim_id"))
    association = text_of(claim.get("association"))
    evidence = _grounded(claim)
    shot_id, timestamp = _locate(evidence)
    if not evidence:
        violations.append(
            violation(
                "EVIDENCE_BEFORE_CLAIM",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="evidence_before_claim",
                detail="association has no shot-grounded observed form",
            )
        )
        return violations, gaps

    visual = _visual_text(claim, evidence)
    bag = token_bag(visual)
    negated = negated_words(visual)
    tokens = _claim_tokens(association)
    if any(contradicted(token, negated) for token in tokens):
        violations.append(
            violation(
                "ABLATION_CONTRADICTION",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="text_stripped_ablation",
                detail="stripped observation negates a claim token",
            )
        )
    elif any(not token_supported(token, bag) for token in tokens):
        violations.append(
            violation(
                "ABLATION_COLLAPSE",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="text_stripped_ablation",
                detail="claim tokens are absent once prose and hints are removed",
            )
        )

    action = text_of(claim.get("action"))
    pressure = text_of(claim.get("pressure"))
    if not action or not pressure:
        violations.append(
            violation(
                "STATIC_DECORATION",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="action_under_pressure",
                detail="association has no action under pressure",
            )
        )
    elif not shares(action, bag):
        violations.append(
            violation(
                "ACTION_UNGROUNDED",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="action_under_pressure",
                detail="action does not meet the observed form",
            )
        )

    stage = text_of(claim.get("stage")).lower()
    if stage == "convergence_with_choice" and not text_of(claim.get("choice")):
        violations.append(
            violation(
                "CHOICE_UNGROUNDED",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="action_under_pressure",
                detail="convergence claim has no choice",
            )
        )

    if _CLOSURE.search(association):
        violations.append(
            violation(
                "DECORATIVE_EXPLANATION",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="anti_decorative",
                detail="association explains a fixed meaning",
            )
        )

    prevalence = text_of(claim.get("prevalence")).lower()
    if prevalence not in {"high", "low"}:
        gaps.append(
            violation(
                "CLICHE_PREVALENCE_UNKNOWN",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="anti_decorative",
                detail="prevalence was not supplied",
            )
        )
        return violations, gaps

    if prevalence == "high":
        count = claim.get("recurrence_count")
        mutation = text_of(claim.get("mutation")).lower()
        if isinstance(count, bool) or not isinstance(count, int):
            gaps.append(
                violation(
                    "RECURRENCE_UNKNOWN",
                    shot_id=shot_id,
                    timestamp=timestamp,
                    track_id=track,
                    formula="anti_decorative",
                    detail="recurrence_count is missing",
                )
            )
        elif count < 2 or mutation in _EMPTY_MUTATION:
            violations.append(
                violation(
                    "DECORATIVE_CLICHE",
                    shot_id=shot_id,
                    timestamp=timestamp,
                    track_id=track,
                    formula="anti_decorative",
                    detail="high prevalence without diegetic recurrence or mutation",
                )
            )
    return violations, gaps


def check_evidence(claims: object) -> dict[str, object]:
    gaps: list[dict[str, str]] = []
    if not isinstance(claims, list):
        gaps.append(
            violation(
                "PACKET_INVALID",
                formula="evidence_before_claim",
                detail="claims missing",
            )
        )
        return section("INCOMPLETE", [], gaps)
    if not claims:
        gaps.append(violation("NO_CLAIMS", formula="evidence_before_claim", detail="no claims"))
        return section("INCOMPLETE", [], gaps)
    violations: list[dict[str, str]] = []
    for item in claims:
        row = as_mapping(item)
        if row is None:
            gaps.append(violation("PACKET_INVALID", detail="claim is not a record"))
            continue
        claim_violations, claim_gaps = _check_claim(row)
        violations.extend(claim_violations)
        gaps.extend(claim_gaps)
    return section(status_of(violations, gaps), violations, gaps)
