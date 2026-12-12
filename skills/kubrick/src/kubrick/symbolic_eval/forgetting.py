"""Shot-linked pressure and choice ledger, with a silent-forgetting audit.

Missing provenance stops the audit. It does not become an accusation.
"""

from __future__ import annotations

from dataclasses import dataclass

from kubrick.runtime.value_coerce import as_mapping
from kubrick.runtime.value_coerce import as_text as text_of
from kubrick.symbolic_eval.common import section, status_of, timestamp_ms, violation


@dataclass(frozen=True)
class Row:
    shot_id: str
    timestamp: str
    millis: int
    scene_id: str
    character_id: str
    symbol_id: str
    pressure: str
    choice: str
    release: str


@dataclass(frozen=True)
class Appearance:
    shot_id: str
    timestamp: str
    millis: int
    scene_id: str
    character_id: str


def _gap(code: str, **kwargs: str) -> dict[str, str]:
    return violation(code, formula="silent_forgetting", **kwargs)


def _parse_entry(item: object) -> tuple[Row | None, list[dict[str, str]]]:
    row = as_mapping(item)
    gaps: list[dict[str, str]] = []
    if row is None:
        return None, [_gap("PACKET_INVALID", detail="ledger row is not a record")]
    shot_id = text_of(row.get("shot_id"))
    timestamp = text_of(row.get("timestamp"))
    scene_id = text_of(row.get("scene_id"))
    character_id = text_of(row.get("character_id"))
    symbol_id = text_of(row.get("symbol_id"))
    pressure = text_of(row.get("pressure"))
    choice = text_of(row.get("choice"))
    release = text_of(row.get("release"))
    reason = text_of(row.get("interaction_reason"))
    provenance = text_of(row.get("provenance_ref"))
    millis = timestamp_ms(row.get("timestamp"))
    locate = {"shot_id": shot_id, "timestamp": timestamp, "track_id": f"{character_id}:{symbol_id}"}
    if not shot_id:
        gaps.append(_gap("MISSING_SHOT_ID", **locate, detail="shot id is required"))
    if millis is None:
        gaps.append(_gap("MISSING_TIMESTAMP", **locate, detail="timestamp is unreadable"))
    if not scene_id:
        gaps.append(_gap("MISSING_SCENE_ID", **locate, detail="scene id is required"))
    if not character_id:
        gaps.append(_gap("MISSING_CHARACTER_ID", **locate, detail="character id is required"))
    if not symbol_id:
        gaps.append(_gap("MISSING_SYMBOL_ID", **locate, detail="symbol id is required"))
    if not reason:
        gaps.append(
            _gap(
                "MISSING_INTERACTION_REASON",
                **locate,
                detail="interaction reason is required",
            )
        )
    if not provenance:
        gaps.append(_gap("MISSING_PROVENANCE", **locate, detail="provenance ref is required"))
    if not pressure and not choice:
        gaps.append(_gap("EMPTY_PRESSURE_CHOICE", **locate, detail="pressure and choice are empty"))
    span = as_mapping(row.get("time_span"))
    if span is None:
        gaps.append(_gap("MISSING_TIME_SPAN", **locate, detail="time span is required"))
    else:
        start = timestamp_ms(span.get("start"))
        end = timestamp_ms(span.get("end"))
        if start is None or end is None:
            gaps.append(_gap("MISSING_TIME_SPAN", **locate, detail="time span is unreadable"))
        elif end < start:
            gaps.append(_gap("TIME_SPAN_ORDER", **locate, detail="time span ends before it starts"))
    if gaps or millis is None:
        return None, gaps
    return (
        Row(
            shot_id,
            timestamp,
            millis,
            scene_id,
            character_id,
            symbol_id,
            pressure,
            choice,
            release,
        ),
        [],
    )


def _parse_appearance(item: object) -> tuple[Appearance | None, dict[str, str] | None]:
    row = as_mapping(item)
    if row is None:
        return None, _gap("PACKET_INVALID", detail="appearance is not a record")
    shot_id = text_of(row.get("shot_id"))
    timestamp = text_of(row.get("timestamp"))
    scene_id = text_of(row.get("scene_id"))
    character_id = text_of(row.get("character_id"))
    millis = timestamp_ms(row.get("timestamp"))
    if not shot_id or millis is None or not scene_id or not character_id:
        return None, _gap(
            "UNGROUNDED_APPEARANCE",
            shot_id=shot_id,
            timestamp=timestamp,
            track_id=character_id,
            detail="appearance needs shot, time, scene, and character",
        )
    return Appearance(shot_id, timestamp, millis, scene_id, character_id), None


def _earliest(scene: str, rows: list[Row], appearances: list[Appearance]) -> int:
    times = [row.millis for row in rows if row.scene_id == scene]
    times.extend(item.millis for item in appearances if item.scene_id == scene)
    return min(times) if times else 0


def _audit_rows(rows: list[Row], appearances: list[Appearance]) -> list[dict[str, str]]:
    scenes = sorted({row.scene_id for row in rows} | {item.scene_id for item in appearances})
    violations: list[dict[str, str]] = []
    for entry in rows:
        if entry.release:
            continue
        release_at = min(
            (
                row.millis
                for row in rows
                if row.millis > entry.millis
                and row.character_id == entry.character_id
                and row.symbol_id == entry.symbol_id
                and row.release
            ),
            default=None,
        )
        later = [
            scene
            for scene in scenes
            if scene != entry.scene_id
            and _earliest(scene, rows, appearances) > entry.millis
        ]
        later.sort(key=lambda scene: _earliest(scene, rows, appearances))
        for scene in later:
            if release_at is not None and _earliest(scene, rows, appearances) >= release_at:
                break
            present = [
                (item.millis, item.shot_id)
                for item in appearances
                if item.scene_id == scene and item.character_id == entry.character_id
            ]
            present.extend(
                (row.millis, row.shot_id)
                for row in rows
                if row.scene_id == scene and row.character_id == entry.character_id
            )
            if not present:
                continue
            same_symbol = [
                row
                for row in rows
                if row.scene_id == scene
                and row.character_id == entry.character_id
                and row.symbol_id == entry.symbol_id
            ]
            if any(row.release for row in same_symbol):
                break
            if any(row.pressure for row in same_symbol):
                continue
            later_shot = min(present)[1]
            violations.append(
                violation(
                    "SILENT_FORGETTING",
                    shot_id=entry.shot_id,
                    timestamp=entry.timestamp,
                    track_id=f"{entry.character_id}:{entry.symbol_id}",
                    formula="silent_forgetting",
                    detail=f"open pressure absent at {later_shot}",
                )
            )
            break
    return violations


def audit_forgetting(ledger: object) -> dict[str, object]:
    gaps: list[dict[str, str]] = []
    row = as_mapping(ledger)
    if row is None:
        gaps.append(_gap("PACKET_INVALID", detail="ledger missing"))
        return section("INCOMPLETE", [], gaps)
    raw_entries = row.get("entries")
    if not isinstance(raw_entries, list) or not raw_entries:
        gaps.append(_gap("LEDGER_EMPTY", detail="ledger has no rows"))
        return section("INCOMPLETE", [], gaps)
    parsed: list[Row] = []
    for item in raw_entries:
        entry, entry_gaps = _parse_entry(item)
        gaps.extend(entry_gaps)
        if entry is not None:
            parsed.append(entry)
    appearances: list[Appearance] = []
    raw_appearances = row.get("appearances", [])
    if raw_appearances is None:
        raw_appearances = []
    if not isinstance(raw_appearances, list):
        gaps.append(_gap("PACKET_INVALID", detail="appearances are not a list"))
    else:
        for item in raw_appearances:
            appearance, gap = _parse_appearance(item)
            if gap is not None:
                gaps.append(gap)
            if appearance is not None:
                appearances.append(appearance)
    if gaps:
        return section("INCOMPLETE", [], gaps)
    violations = _audit_rows(parsed, appearances)
    return section(status_of(violations, []), violations, [])
