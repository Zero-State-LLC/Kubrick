"""Read storyboard records with shared precedence and identity rules."""
from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.runtime.value_coerce import as_float


def frame_id(frame: Mapping[str, object], index: int) -> str:
    raw = frame.get("frame_id")
    if isinstance(raw, str) and raw.strip():
        return raw.strip()
    return f"frame-{index:03d}"


def frame_field(frame: Mapping[str, object], key: str) -> object:
    if key in frame and frame.get(key) is not None:
        return frame.get(key)
    params = frame.get("provider_parameters")
    if isinstance(params, Mapping) and params.get(key) is not None:
        return params.get(key)
    return None


def characters_of(document: Mapping[str, object]) -> dict[str, Mapping[str, object]]:
    raw = document.get("characters")
    if not isinstance(raw, Mapping):
        return {}
    return {str(key): value for key, value in raw.items() if isinstance(value, Mapping)}


def reference_id(ref: Mapping[str, object]) -> str:
    for key in ("path", "mediaObjectId"):
        value = ref.get(key)
        if isinstance(value, str) and value.strip():
            return value.strip()
    return "reference"


def screen_mode(frame: Mapping[str, object]) -> tuple[str, list[str]]:
    """``cast`` when that key is present, else ``characters``, else ``absent``."""
    cast = frame_field(frame, "cast")
    if isinstance(cast, Sequence) and not isinstance(cast, (str, bytes)):
        return "cast", [str(item).strip() for item in cast if str(item).strip()]
    characters = frame_field(frame, "characters")
    if isinstance(characters, Sequence) and not isinstance(characters, (str, bytes)):
        return "characters", [str(item).strip() for item in characters if str(item).strip()]
    return "absent", []


def chain_source(frame: Mapping[str, object]) -> str | None:
    raw = frame_field(frame, "join")
    if isinstance(raw, Mapping):
        source = raw.get("chain_from")
        if isinstance(source, str) and source.strip():
            return source.strip()
    return None


def shot_name(frame: Mapping[str, object], index: int) -> str:
    raw = frame_field(frame, "shot_id")
    if isinstance(raw, str) and raw.strip():
        return raw.strip()
    return frame_id(frame, index)


def shot_labels(frame: Mapping[str, object], index: int) -> set[str]:
    labels = {frame_id(frame, index)}
    raw = frame_field(frame, "shot_id")
    if isinstance(raw, str) and raw.strip():
        labels.add(raw.strip())
    return labels


def frames_of(document: Mapping[str, object]) -> list[Mapping[str, object]]:
    raw = document.get("frames")
    if not isinstance(raw, Sequence) or isinstance(raw, (str, bytes)):
        return []
    return [frame for frame in raw if isinstance(frame, Mapping)]


def warning(
    code: str,
    shot: str | None,
    message: str,
    recommendation: str,
    *,
    character: str | None = None,
) -> dict[str, str | None]:
    found: dict[str, str | None] = {
        "code": code,
        "shot": shot,
        "message": message,
        "recommendation": recommendation,
    }
    if character is not None:
        found["character"] = character
    return found


def planned_duration(frame: Mapping[str, object], default: float = 8.0) -> float:
    for key in ("duration_seconds", "durationSeconds", "duration"):
        parsed = as_float(frame_field(frame, key))
        if parsed is not None:
            return parsed
    return default
