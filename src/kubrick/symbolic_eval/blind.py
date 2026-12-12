"""Hint-free blind reader. Residue must be recoverable from observed form."""

from __future__ import annotations

from collections.abc import Mapping

from kubrick.runtime.value_coerce import as_mapping
from kubrick.runtime.value_coerce import as_text as text_of
from kubrick.symbolic_eval.common import (
    content_tokens,
    contradicted,
    negated_words,
    section,
    status_of,
    token_bag,
    token_supported,
    violation,
)


def _observed_text(claim: Mapping[str, object]) -> str:
    parts: list[str] = []
    evidence = claim.get("evidence")
    if isinstance(evidence, list):
        for item in evidence:
            row = as_mapping(item)
            if row is not None:
                parts.append(text_of(row.get("observed_form")))
    parts.append(text_of(claim.get("text_stripped_observation")))
    return " ".join(part for part in parts if part)


def _hint_text(claim: Mapping[str, object]) -> str:
    hints = claim.get("hints")
    if isinstance(hints, str):
        return hints
    if isinstance(hints, list):
        return " ".join(text_of(item) for item in hints)
    return ""


def _locate(claim: Mapping[str, object]) -> tuple[str, str]:
    evidence = claim.get("evidence")
    if not isinstance(evidence, list):
        return "", ""
    for item in evidence:
        row = as_mapping(item)
        if row is None:
            continue
        shot_id = text_of(row.get("shot_id"))
        if shot_id:
            return shot_id, text_of(row.get("timestamp"))
    return "", ""


def _check_claim(claim: Mapping[str, object]) -> tuple[list[dict[str, str]], list[dict[str, str]]]:
    violations: list[dict[str, str]] = []
    gaps: list[dict[str, str]] = []
    track = text_of(claim.get("claim_id"))
    shot_id, timestamp = _locate(claim)
    residue = text_of(claim.get("residue"))
    observed = _observed_text(claim)
    if not residue:
        gaps.append(
            violation(
                "BLIND_RESIDUE_MISSING",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="hint_free_blind_reader",
                detail="residue text is empty",
            )
        )
        return violations, gaps
    if not observed:
        gaps.append(
            violation(
                "BLIND_OBSERVATION_MISSING",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="hint_free_blind_reader",
                detail="observed form is empty",
            )
        )
        return violations, gaps
    bag = token_bag(observed)
    residue_tokens = content_tokens(residue)
    negated = negated_words(residue)
    if any(contradicted(token, negated) for token in content_tokens(observed)):
        violations.append(
            violation(
                "BLIND_CONTRADICTION",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="hint_free_blind_reader",
                detail="residue negates an observed token",
            )
        )
        return violations, gaps
    missing = [token for token in residue_tokens if not token_supported(token, bag)]
    if not residue_tokens:
        gaps.append(
            violation(
                "BLIND_RESIDUE_MISSING",
                shot_id=shot_id,
                timestamp=timestamp,
                track_id=track,
                formula="hint_free_blind_reader",
                detail="residue has no content tokens",
            )
        )
        return violations, gaps
    if not missing:
        return violations, gaps
    hint_bag = token_bag(_hint_text(claim))
    if hint_bag and all(token_supported(token, hint_bag) for token in missing):
        code = "BLIND_HINT_REQUIRED"
        detail = "residue is recoverable only from hints"
    else:
        code = "BLIND_UNRECOVERABLE"
        detail = "residue is not in the observed form"
    violations.append(
        violation(
            code,
            shot_id=shot_id,
            timestamp=timestamp,
            track_id=track,
            formula="hint_free_blind_reader",
            detail=detail,
        )
    )
    return violations, gaps


def check_blind_reader(claims: object) -> dict[str, object]:
    gaps: list[dict[str, str]] = []
    if not isinstance(claims, list):
        gaps.append(
            violation(
                "PACKET_INVALID",
                formula="hint_free_blind_reader",
                detail="claims missing",
            )
        )
        return section("INCOMPLETE", [], gaps)
    if not claims:
        gaps.append(violation("NO_CLAIMS", formula="hint_free_blind_reader", detail="no claims"))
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
