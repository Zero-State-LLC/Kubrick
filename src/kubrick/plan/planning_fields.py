#!/usr/bin/env python3
"""Storyboard fields copied into symbolic state and adapter documents.

Issues #33–#38 add optional frame and root keys. The tuples live here so
``continuity_locks`` and ``shot_plan`` stay under 500 lines.
"""
from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.plan.brief_constraints import collect_character_locks, packet_locks
from kubrick.runtime.value_coerce import as_float

FRAME_KEYS = (
    "join",
    "opens_with",
    "prop_states",
    "characters",
    "wardrobe",
    "apply_techniques",
    "action",
    "reference_images",
    "cast",
    "start_frame",
    "counts",
    "shot_id",
    "screen_side",
    "axis_change",
    "light_states",
    "object_states",
    "keep",
    "camera",
    "cut",
    "framing",
    "end_framing",
    "continuity",
    "location_ref",
)
# Keys a plan, a storyboard frame, or an adapter frame may carry. Anything else
# warns UNKNOWN_FIELD instead of disappearing without a trace.
KNOWN_FRAME_KEYS = frozenset({
    *FRAME_KEYS,
    "frame_id",
    "ordinal",
    "node_states",
    "motif_ownership",
    "material_states",
    "residue",
    "residue_add",
    "convergence_sites",
    "required_mutations",
    "prohibited_resets",
    "allow_resets",
    "duration_seconds",
    "durationSeconds",
    "duration",
    "title",
    "scene",
    "sound",
    "audio_sound",
    "speech_lines",
    "dialogue",
    "lines",
    "speech",
    "negative_constraints",
    "prompt",
    "state_constraints",
    "continuity_from_previous",
    "provider_parameters",
    "qualityPreset",
    "quality_preset",
    "aspect_ratio",
    "aspectRatio",
    "board_measurements",
    "board_evidence",
    "ask",
    "video_prompt",
    "videoPrompt",
    "camera_axis",
    "wardrobe_lock",
    "prop_identity",
    "prop_actions",
    "focal_length_mm",
    "camera_height_m",
    "light_direction",
    "room_id",
    "lighting_state",
    "transition",
    "start_source",
    "chain_from_last_frame",
    "extend",
    "extension",
    "last_frame",
    "mask",
    "chain_mode",
    "motion_settled",
    "clip_id",
})
PREP_KEYS = (
    "audio_strategy",
    "budget_cap_credits",
    "model",
    "input_mode",
    "as_of",
    "drift_max_age_days",
    "capability_max_age_days",
)
ROOT_KEYS = (
    "props",
    "characters",
    "short_beat_threshold_seconds",
    "location",
    "counts",
    "locks",
    "keep",
    "delivery",
    *PREP_KEYS,
)
# Document contracts the craft gates read. They stay off ROOT_KEYS so symbolic
# propagation does not copy them, and document_from_sources still carries them
# into adapter prep.
CRAFT_ROOT_KEYS = (
    "contact_sheets",
    "reference_slots",
    "prop_invariants",
)


def planning_frame_fields(spec: Mapping[str, object]) -> dict[str, object]:
    found = {
        key: spec[key]
        for key in FRAME_KEYS
        if key != "camera" and key in spec and spec.get(key) is not None
    }

    camera = carried_camera(spec.get("camera"))
    if camera:
        found["camera"] = camera
    return found


def planning_root_fields(plan: Mapping[str, object]) -> dict[str, object]:
    return {key: plan[key] for key in ROOT_KEYS if key in plan and plan.get(key) is not None}


def _copy_present(
    source: Mapping[str, object],
    doc: dict[str, object],
    keys: Sequence[str],
) -> None:
    for key in keys:
        if key not in doc and key in source and source.get(key) is not None:
            doc[key] = source[key]


def prep_fields(source: Mapping[str, object]) -> dict[str, object]:
    return {key: source[key] for key in PREP_KEYS if key in source and source.get(key) is not None}


def _copy_maps(source: Mapping[str, object], doc: dict[str, object], keys: Sequence[str]) -> None:
    for key in keys:
        if key not in doc and isinstance(source.get(key), Mapping):
            doc[key] = source[key]


def _copy_list(source: Mapping[str, object], doc: dict[str, object], key: str) -> None:
    value = source.get(key)
    if key in doc or isinstance(value, (str, bytes)) or not isinstance(value, Sequence):
        return
    if value:
        doc[key] = list(value)


def document_from_packet(packet: Mapping[str, object]) -> dict[str, object]:
    doc: dict[str, object] = {}
    _copy_maps(packet, doc, ("characters", "props", "location", "counts"))
    _copy_list(packet, doc, "locks")
    _copy_list(packet, doc, "keep")
    locks = packet_locks(packet)
    if locks:
        doc["character_locks"] = locks
    if packet.get("strict") is True:
        doc["strict"] = True
    threshold = packet.get("short_beat_threshold_seconds")
    if isinstance(threshold, (int, float)) and not isinstance(threshold, bool):
        doc["short_beat_threshold_seconds"] = threshold
    doc.update(prep_fields(packet))
    return doc


def document_from_sources(
    graph: Mapping[str, object],
    storyboard: Mapping[str, object] | None,
) -> dict[str, object]:
    doc: dict[str, object] = {}
    locks = collect_character_locks(graph)
    if isinstance(storyboard, Mapping):
        doc.update(planning_root_fields(storyboard))
        _copy_present(storyboard, doc, CRAFT_ROOT_KEYS)
        if storyboard.get("strict") is True:
            doc["strict"] = True
        locks.extend(collect_character_locks(storyboard))
    if locks:
        doc["character_locks"] = list(dict.fromkeys(locks))
    _copy_maps(graph, doc, ("characters", "props", "location", "counts"))
    _copy_present(graph, doc, CRAFT_ROOT_KEYS)
    _copy_list(graph, doc, "locks")
    if graph.get("strict") is True:
        doc["strict"] = True
    threshold = graph.get("short_beat_threshold_seconds")
    if "short_beat_threshold_seconds" not in doc and threshold is not None:
        doc["short_beat_threshold_seconds"] = threshold
    return doc


def _text_value(value: object) -> str | list[str] | None:
    if isinstance(value, str):
        text = value.strip()
        return text or None
    if isinstance(value, list):
        items = [item.strip() for item in value if isinstance(item, str) and item.strip()]
        if items and len(items) == len(value):
            return items
    return None


def lens_number(value: object) -> int | float | None:
    parsed = as_float(value)
    if parsed is None or parsed <= 0:
        return None
    return int(parsed) if float(parsed).is_integer() else float(parsed)


def carried_camera(value: object) -> dict[str, object] | None:
    """Camera object safe for the storyboard schema. Unknown subkeys are omitted."""
    if not isinstance(value, Mapping):
        return None
    kept: dict[str, object] = {}
    for key in ("size", "angle", "move", "focus"):
        if key not in value or value.get(key) is None:
            continue
        text = _text_value(value.get(key))
        if text is not None:
            kept[key] = text
    if "lens_mm" in value and value.get("lens_mm") is not None:
        millimetres = lens_number(value.get("lens_mm"))
        if millimetres is not None:
            kept["lens_mm"] = millimetres
    return kept or None
