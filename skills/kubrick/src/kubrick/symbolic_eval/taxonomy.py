"""Three-level cinematography rubric. Closed tokens, no film-grammar edits."""

from __future__ import annotations

from dataclasses import dataclass

from kubrick.runtime.value_coerce import as_mapping
from kubrick.runtime.value_coerce import as_text as text_of
from kubrick.symbolic_eval.common import (
    merge_status,
    section,
    status_of,
    timestamp_ms,
    violation,
)

DIMENSIONS = (
    "shot_scale",
    "angle",
    "composition",
    "camera_movement",
    "lighting",
    "color",
    "focal_length",
)
VOCAB: dict[str, tuple[str, ...]] = {
    "shot_scale": (
        "extreme_wide",
        "wide",
        "medium_wide",
        "medium",
        "medium_close",
        "close",
        "extreme_close",
    ),
    "angle": ("eye_level", "low", "high", "overhead", "dutch"),
    "composition": (
        "centered",
        "rule_of_thirds",
        "negative_space",
        "frame_within_frame",
        "leading_lines",
    ),
    "camera_movement": ("static", "pan", "tilt", "dolly", "track", "crane", "handheld"),
    "lighting": (
        "high_key",
        "low_key",
        "backlight",
        "side_light",
        "practical",
        "motivated_natural",
    ),
    "color": ("neutral", "warm", "cool", "desaturated", "saturated", "monochrome"),
    "focal_length": ("wide", "normal", "telephoto"),
}
CRITERIA: dict[str, str] = {
    name: (
        f"Exactly one token from the {name} vocabulary. "
        "Any other token is NOT_COMPUTABLE."
    )
    for name in DIMENSIONS
}
_ORDERED = ("shot_scale", "focal_length")


def norm_token(value: object) -> str:
    raw = text_of(value).lower().replace("-", " ").replace("_", " ")
    return "_".join(raw.split())


@dataclass(frozen=True)
class Shot:
    shot_id: str
    timestamp: str
    millis: int
    values: dict[str, str]
    continuity: tuple[dict[str, str], ...]


def _level(
    violations: list[dict[str, str]],
    gaps: list[dict[str, str]],
) -> dict[str, object]:
    return {
        "status": status_of(violations, gaps),
        "violations": violations,
        "gaps": gaps,
    }


def _blank_levels(code: str, detail: str) -> dict[str, object]:
    gap = [violation(code, formula="within_shot", detail=detail)]
    levels = {
        name: _level([], gap) for name in ("within_shot", "cross_shot", "sequence_trajectory")
    }
    return section("INCOMPLETE", [], gap, levels=levels, criteria=dict(CRITERIA))


def _parse_shot(item: object) -> tuple[Shot | None, list[dict[str, str]]]:
    row = as_mapping(item)
    if row is None:
        return None, [
            violation("PACKET_INVALID", formula="within_shot", detail="shot is not a record")
        ]
    shot_id = text_of(row.get("shot_id"))
    timestamp = text_of(row.get("timestamp"))
    millis = timestamp_ms(row.get("timestamp"))
    gaps: list[dict[str, str]] = []
    if not shot_id or millis is None:
        gaps.append(
            violation(
                "UNGROUNDED_SHOT",
                shot_id=shot_id,
                timestamp=timestamp,
                formula="within_shot",
                detail="shot id and timestamp are required",
            )
        )
        return None, gaps
    raw_values = as_mapping(row.get("dimensions"))
    values: dict[str, str] = {}
    if raw_values is None:
        for name in DIMENSIONS:
            gaps.append(
                violation(
                    "MISSING_DIMENSION",
                    shot_id=shot_id,
                    timestamp=timestamp,
                    track_id=name,
                    formula="within_shot",
                    detail=name,
                )
            )
    else:
        normalized = {norm_token(key): norm_token(val) for key, val in raw_values.items()}
        for name in DIMENSIONS:
            token = normalized.get(name, "")
            if not token:
                gaps.append(
                    violation(
                        "MISSING_DIMENSION",
                        shot_id=shot_id,
                        timestamp=timestamp,
                        track_id=name,
                        formula="within_shot",
                        detail=name,
                    )
                )
                continue
            if token not in VOCAB[name]:
                gaps.append(
                    violation(
                        "UNKNOWN_DIMENSION_VALUE",
                        shot_id=shot_id,
                        timestamp=timestamp,
                        track_id=name,
                        formula="within_shot",
                        detail=token,
                    )
                )
                continue
            values[name] = token
        for key in normalized:
            if key not in VOCAB:
                gaps.append(
                    violation(
                        "UNKNOWN_DIMENSION",
                        shot_id=shot_id,
                        timestamp=timestamp,
                        track_id=key,
                        formula="within_shot",
                        detail=key,
                    )
                )
    links: list[dict[str, str]] = []
    raw_links = row.get("continuity", [])
    if raw_links is None:
        raw_links = []
    if not isinstance(raw_links, list):
        gaps.append(
            violation(
                "CONTINUITY_MALFORMED",
                shot_id=shot_id,
                timestamp=timestamp,
                formula="cross_shot",
                detail="continuity is not a list",
            )
        )
    else:
        for link in raw_links:
            mapped = as_mapping(link)
            if mapped is None:
                gaps.append(
                    violation(
                        "CONTINUITY_MALFORMED",
                        shot_id=shot_id,
                        timestamp=timestamp,
                        formula="cross_shot",
                        detail="continuity entry is not a record",
                    )
                )
                continue
            links.append(
                {
                    "against": text_of(mapped.get("against")),
                    "dimension": norm_token(mapped.get("dimension")),
                    "relation": norm_token(mapped.get("relation")),
                    "reason": text_of(mapped.get("reason")),
                }
            )
    return Shot(shot_id, timestamp, millis, values, tuple(links)), gaps


def _cross(
    shot: Shot,
    index: dict[str, Shot],
) -> tuple[list[dict[str, str]], list[dict[str, str]]]:
    violations: list[dict[str, str]] = []
    gaps: list[dict[str, str]] = []
    for link in shot.continuity:
        against = link["against"]
        dimension = link["dimension"]
        relation = link["relation"]
        if dimension not in VOCAB:
            gaps.append(
                violation(
                    "UNKNOWN_DIMENSION",
                    shot_id=shot.shot_id,
                    timestamp=shot.timestamp,
                    track_id=dimension,
                    formula="cross_shot",
                    detail=dimension,
                )
            )
            continue
        if not against or against == shot.shot_id:
            gaps.append(
                violation(
                    "SELF_CONTINUITY",
                    shot_id=shot.shot_id,
                    timestamp=shot.timestamp,
                    track_id=dimension,
                    formula="cross_shot",
                    detail=against,
                )
            )
            continue
        other = index.get(against)
        if other is None:
            gaps.append(
                violation(
                    "UNKNOWN_SHOT",
                    shot_id=shot.shot_id,
                    timestamp=shot.timestamp,
                    track_id=dimension,
                    formula="cross_shot",
                    detail=against,
                )
            )
            continue
        if relation not in {"hold", "change"}:
            gaps.append(
                violation(
                    "UNKNOWN_RELATION",
                    shot_id=shot.shot_id,
                    timestamp=shot.timestamp,
                    track_id=dimension,
                    formula="cross_shot",
                    detail=relation,
                )
            )
            continue
        left = shot.values.get(dimension, "")
        right = other.values.get(dimension, "")
        if left not in VOCAB[dimension] or right not in VOCAB[dimension]:
            continue
        same = left == right
        if relation == "hold" and not same:
            violations.append(
                violation(
                    "DIMENSION_CONTRADICTION",
                    shot_id=shot.shot_id,
                    timestamp=shot.timestamp,
                    track_id=dimension,
                    formula="cross_shot",
                    detail=f"hold disagrees with {against}",
                )
            )
        if relation == "change" and same:
            violations.append(
                violation(
                    "DIMENSION_CONTRADICTION",
                    shot_id=shot.shot_id,
                    timestamp=shot.timestamp,
                    track_id=dimension,
                    formula="cross_shot",
                    detail=f"change matches {against}",
                )
            )
        if relation == "change" and not link["reason"]:
            gaps.append(
                violation(
                    "MISSING_CHANGE_REASON",
                    shot_id=shot.shot_id,
                    timestamp=shot.timestamp,
                    track_id=dimension,
                    formula="cross_shot",
                    detail=against,
                )
            )
    return violations, gaps


def _direction(direction: str, values: list[int]) -> bool:
    if len(values) < 2:
        return False
    if direction == "hold":
        return all(item == values[0] for item in values)
    pairs = zip(values, values[1:])
    if direction == "tighten":
        return values[-1] > values[0] and all(right >= left for left, right in pairs)
    if direction == "widen":
        return values[-1] < values[0] and all(right <= left for left, right in pairs)
    return False


def _trajectory(
    shots: list[Shot],
    claims: list[dict[str, str]],
) -> tuple[list[dict[str, str]], list[dict[str, str]]]:
    violations: list[dict[str, str]] = []
    gaps: list[dict[str, str]] = []
    ordered = sorted(shots, key=lambda shot: (shot.millis, shot.shot_id))
    for claim in claims:
        dimension = claim["dimension"]
        direction = claim["direction"]
        if dimension not in VOCAB:
            gaps.append(
                violation(
                    "UNKNOWN_DIMENSION",
                    track_id=dimension,
                    formula="sequence_trajectory",
                    detail=dimension,
                )
            )
            continue
        if direction not in {"tighten", "hold", "widen"}:
            gaps.append(
                violation(
                    "UNKNOWN_TRAJECTORY",
                    track_id=dimension,
                    formula="sequence_trajectory",
                    detail=direction,
                )
            )
            continue
        if dimension not in _ORDERED:
            gaps.append(
                violation(
                    "UNSUPPORTED_TRAJECTORY",
                    track_id=dimension,
                    formula="sequence_trajectory",
                    detail=direction,
                )
            )
            continue
        series: list[int] = []
        readable = True
        for shot in ordered:
            token = shot.values.get(dimension, "")
            if token not in VOCAB[dimension]:
                readable = False
                break
            series.append(VOCAB[dimension].index(token))
        if not readable or len(series) < 2:
            gaps.append(
                violation(
                    "TRAJECTORY_UNREADABLE",
                    track_id=dimension,
                    formula="sequence_trajectory",
                    detail=direction,
                )
            )
            continue
        if not _direction(direction, series):
            last = ordered[-1]
            violations.append(
                violation(
                    "TRAJECTORY_CONTRADICTION",
                    shot_id=last.shot_id,
                    timestamp=last.timestamp,
                    track_id=dimension,
                    formula="sequence_trajectory",
                    detail=direction,
                )
            )
    return violations, gaps


def evaluate_taxonomy(packet: object) -> dict[str, object]:
    row = as_mapping(packet)
    if row is None:
        return _blank_levels("MISSING_TAXONOMY", "cinematography missing")
    raw_shots = row.get("shots")
    if not isinstance(raw_shots, list) or not raw_shots:
        return _blank_levels("MISSING_TAXONOMY", "cinematography shots missing")
    shots: list[Shot] = []
    within_gaps: list[dict[str, str]] = []
    cross_gaps: list[dict[str, str]] = []
    for item in raw_shots:
        shot, gaps = _parse_shot(item)
        for gap in gaps:
            if gap["formula"] == "cross_shot":
                cross_gaps.append(gap)
            else:
                within_gaps.append(gap)
        if shot is not None:
            shots.append(shot)
    index: dict[str, Shot] = {}
    for shot in shots:
        if shot.shot_id in index:
            within_gaps.append(
                violation(
                    "DUPLICATE_SHOT_ID",
                    shot_id=shot.shot_id,
                    timestamp=shot.timestamp,
                    formula="within_shot",
                    detail="duplicate shot id",
                )
            )
            continue
        index[shot.shot_id] = shot
    cross_violations: list[dict[str, str]] = []
    for shot in index.values():
        found_violations, found_gaps = _cross(shot, index)
        cross_violations.extend(found_violations)
        cross_gaps.extend(found_gaps)
    raw_trajectory = row.get("trajectory", [])
    claims: list[dict[str, str]] = []
    trajectory_gaps: list[dict[str, str]] = []
    if raw_trajectory is None:
        raw_trajectory = []
    if not isinstance(raw_trajectory, list):
        trajectory_gaps.append(
            violation(
                "TRAJECTORY_MALFORMED",
                formula="sequence_trajectory",
                detail="trajectory is not a list",
            )
        )
    else:
        for item in raw_trajectory:
            mapped = as_mapping(item)
            if mapped is None:
                trajectory_gaps.append(
                    violation(
                        "TRAJECTORY_MALFORMED",
                        formula="sequence_trajectory",
                        detail="trajectory entry is not a record",
                    )
                )
                continue
            claims.append(
                {
                    "dimension": norm_token(mapped.get("dimension")),
                    "direction": norm_token(mapped.get("direction")),
                }
            )
    found_violations, found_gaps = _trajectory(list(index.values()), claims)
    trajectory_violations = found_violations
    trajectory_gaps.extend(found_gaps)
    levels = {
        "within_shot": _level([], within_gaps),
        "cross_shot": _level(cross_violations, cross_gaps),
        "sequence_trajectory": _level(trajectory_violations, trajectory_gaps),
    }
    violations = cross_violations + trajectory_violations
    gaps = within_gaps + cross_gaps + trajectory_gaps
    overall = merge_status(*(str(level["status"]) for level in levels.values()))
    return section(overall, violations, gaps, levels=levels, criteria=dict(CRITERIA))
