"""Deterministic shot-tag automaton and three soft temporal formulas.

A rejected tag does not become the accepted stage. Later shots are judged
against the last stage that was legal. No visual model is called.
"""

from __future__ import annotations

from dataclasses import dataclass

from kubrick.runtime.value_coerce import as_mapping
from kubrick.runtime.value_coerce import as_text as text_of
from kubrick.symbolic_eval.common import (
    section,
    sort_rows,
    status_of,
    timestamp_ms,
    violation,
)

PROGRESSION = (
    "observed_form",
    "association",
    "recurrence_under_pressure",
    "mutation",
    "convergence_with_choice",
    "residue",
)
_INDEX = {name: index for index, name in enumerate(PROGRESSION)}
_LAST = len(PROGRESSION) - 1


@dataclass(frozen=True)
class Tag:
    shot_id: str
    timestamp: str
    millis: int
    motif_id: str
    stage: str


def _formulas(order: float, residue: float) -> list[dict[str, object]]:
    return [
        {"id": "ordered_progression", "satisfaction": order},
        {"id": "predecessor_seen", "satisfaction": order},
        {"id": "eventually_residue", "satisfaction": residue},
    ]


def _parse(item: object) -> tuple[Tag | None, dict[str, str] | None]:
    row = as_mapping(item)
    if row is None:
        return None, violation("PACKET_INVALID", detail="shot is not a record")
    shot_id = text_of(row.get("shot_id"))
    timestamp = text_of(row.get("timestamp"))
    motif_id = text_of(row.get("motif_id"))
    stage = text_of(row.get("stage")).lower()
    millis = timestamp_ms(row.get("timestamp"))
    if not shot_id or millis is None or not motif_id:
        return None, violation(
            "UNGROUNDED_SHOT",
            shot_id=shot_id,
            timestamp=timestamp,
            track_id=motif_id,
            formula="ordered_progression",
            detail="shot id, timestamp, and motif id are required",
        )
    if stage not in _INDEX:
        return None, violation(
            "UNKNOWN_STAGE",
            shot_id=shot_id,
            timestamp=timestamp,
            track_id=motif_id,
            formula="ordered_progression",
            detail=stage or "missing stage",
        )
    return Tag(shot_id, timestamp, millis, motif_id, stage), None


def _walk(
    tags: list[Tag],
    *,
    sequence_complete: bool,
) -> tuple[list[dict[str, str]], list[dict[str, str]], float, float]:
    violations: list[dict[str, str]] = []
    gaps: list[dict[str, str]] = []
    ordered = sorted(tags, key=lambda tag: (tag.millis, tag.shot_id))
    unique: list[Tag] = []
    seen: set[str] = set()
    for tag in ordered:
        if tag.shot_id in seen:
            gaps.append(
                violation(
                    "DUPLICATE_SHOT_ID",
                    shot_id=tag.shot_id,
                    timestamp=tag.timestamp,
                    track_id=tag.motif_id,
                    formula="ordered_progression",
                    detail="duplicate shot id in one motif",
                )
            )
            continue
        seen.add(tag.shot_id)
        unique.append(tag)
    if not unique:
        return violations, gaps, 0.0, 0.0

    accepted = -1
    breaks = 0
    for tag in unique:
        index = _INDEX[tag.stage]
        if index > accepted + 1:
            breaks += 1
            violations.append(
                violation(
                    "STAGE_SKIP",
                    shot_id=tag.shot_id,
                    timestamp=tag.timestamp,
                    track_id=tag.motif_id,
                    formula="ordered_progression",
                    detail=f"{tag.stage} skips the next legal stage",
                )
            )
            continue
        if index < accepted:
            breaks += 1
            violations.append(
                violation(
                    "STAGE_REGRESSION",
                    shot_id=tag.shot_id,
                    timestamp=tag.timestamp,
                    track_id=tag.motif_id,
                    formula="ordered_progression",
                    detail=f"{tag.stage} returns to an earlier stage",
                )
            )
            continue
        accepted = index

    order_score = max(0.0, 1.0 - (breaks / len(unique)))
    if accepted >= _LAST:
        residue_score = 1.0
    elif sequence_complete:
        residue_score = 0.0
        last = unique[-1]
        violations.append(
            violation(
                "MISSING_RESIDUE",
                shot_id=last.shot_id,
                timestamp=last.timestamp,
                track_id=last.motif_id,
                formula="eventually_residue",
                detail="finished sequence never accepted residue",
            )
        )
    else:
        residue_score = 0.0 if accepted < 0 else (accepted + 1) / len(PROGRESSION)
        if breaks == 0:
            last = unique[-1]
            gaps.append(
                violation(
                    "PROGRESSION_OPEN",
                    shot_id=last.shot_id,
                    timestamp=last.timestamp,
                    track_id=last.motif_id,
                    formula="eventually_residue",
                    detail="residue is not reached and the sequence is unfinished",
                )
            )
    return violations, gaps, order_score, residue_score


def verify_progression(shots: object, *, sequence_complete: bool) -> dict[str, object]:
    gaps: list[dict[str, str]] = []
    if not isinstance(shots, list):
        gaps.append(
            violation("PACKET_INVALID", formula="ordered_progression", detail="shots missing")
        )
        return section("INCOMPLETE", [], gaps, satisfaction=0.0, formulas=_formulas(0.0, 0.0))
    if not shots:
        gaps.append(violation("NO_SHOTS", formula="eventually_residue", detail="no shots"))
        return section("INCOMPLETE", [], gaps, satisfaction=0.0, formulas=_formulas(0.0, 0.0))

    grouped: dict[str, list[Tag]] = {}
    for item in shots:
        tag, gap = _parse(item)
        if gap is not None:
            gaps.append(gap)
        if tag is not None:
            grouped.setdefault(tag.motif_id, []).append(tag)

    violations: list[dict[str, str]] = []
    order_scores: list[float] = []
    residue_scores: list[float] = []
    for motif_id in sorted(grouped):
        motif_violations, motif_gaps, order_score, residue_score = _walk(
            grouped[motif_id],
            sequence_complete=sequence_complete,
        )
        violations.extend(motif_violations)
        gaps.extend(motif_gaps)
        order_scores.append(order_score)
        residue_scores.append(residue_score)

    order = min(order_scores) if order_scores else 0.0
    residue = min(residue_scores) if residue_scores else 0.0
    violations = sort_rows(violations)
    gaps = sort_rows(gaps)
    return section(
        status_of(violations, gaps),
        violations,
        gaps,
        satisfaction=min(order, residue),
        formulas=_formulas(order, residue),
    )
