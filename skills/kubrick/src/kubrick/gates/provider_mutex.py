"""Provider input mutexes that fail closed before a packet is treated as valid.

Veo 3.1 refuses a first frame combined with reference images.
MiniMax H3 refuses a reference video combined with first-frame or last-frame mode.
Other providers are not engaged. No network.
"""

from __future__ import annotations

import re
from collections.abc import Mapping, Sequence

from kubrick.gates.craft_diag import diagnostic
from kubrick.plan.storyboard import frame_id, shot_labels

_VEO = frozenset({"veo-31", "veo-3-1", "veo31"})
_MINIMAX = frozenset({"minimax-h3", "minimaxh3", "hailuo-h3"})
_FIRST = ("first_frame", "firstFrame", "start_frame", "startImage", "start_image")
_LAST = ("last_frame", "lastFrame", "end_frame", "endImage", "end_image")
_REFS = ("reference_images", "referenceImages", "reference_assets")
_VIDEO = ("reference_video", "referenceVideo")
_FRAME_MODES = frozenset({
    "first_frame",
    "last_frame",
    "first_last",
    "first_last_frame",
    "first-last-frame",
    "image_to_video",
})


def canonical_mutex_provider(provider: str | None) -> str | None:
    """Return ``veo-3.1`` or ``minimax-h3`` when the name is one of those models."""
    folded = re.sub(r"[\s_]+", "-", (provider or "").strip().casefold())
    token = folded.replace(".", "")
    if token in _VEO:
        return "veo-3.1"
    if folded in _MINIMAX or token in _MINIMAX:
        return "minimax-h3"
    return None


def _lookup(frame: Mapping[str, object], key: str) -> object:
    if key in frame and frame.get(key) is not None:
        return frame.get(key)
    params = frame.get("provider_parameters")
    if isinstance(params, Mapping):
        return params.get(key)
    return None


def _nonempty(value: object) -> bool:
    if value is None or value is False:
        return False
    if isinstance(value, str):
        return bool(value.strip())
    if isinstance(value, Sequence) and not isinstance(value, (str, bytes)):
        return len(value) > 0
    if isinstance(value, Mapping):
        return len(value) > 0
    return True


def _has(frame: Mapping[str, object], keys: Sequence[str]) -> bool:
    return any(_nonempty(_lookup(frame, key)) for key in keys)


def _frame_mode(frame: Mapping[str, object]) -> bool:
    if _has(frame, _FIRST) or _has(frame, _LAST):
        return True
    for key in ("mode", "input_mode", "frame_mode"):
        raw = _lookup(frame, key)
        if isinstance(raw, str) and raw.strip().casefold().replace(" ", "_") in _FRAME_MODES:
            return True
    return False


def _selected(frame: Mapping[str, object], index: int, selected: set[str] | None) -> bool:
    if selected is None:
        return True
    return bool(shot_labels(frame, index) & selected)


def mutex_diagnostics(
    provider: str | None,
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None = None,
) -> list[dict[str, object]]:
    """Blocking diagnostics for the named provider. Empty when the provider is not gated."""
    name = canonical_mutex_provider(provider)
    if name is None:
        return []
    rows: list[dict[str, object]] = []
    for index, frame in enumerate(frames, start=1):
        if not isinstance(frame, Mapping) or not _selected(frame, index, selected):
            continue
        shot = frame_id(frame, index)
        if name == "veo-3.1" and _has(frame, _FIRST) and _has(frame, _REFS):
            rows.append(diagnostic(
                "PROVIDER_MUTEX_VEO_FIRST_FRAME_REFERENCES",
                f"shot {shot}: Veo 3.1 forbids first_frame combined with reference_images",
                shot=shot,
            ))
        if name == "minimax-h3" and _has(frame, _VIDEO) and _frame_mode(frame):
            rows.append(diagnostic(
                "PROVIDER_MUTEX_MINIMAX_REF_VIDEO_FRAMES",
                (
                    f"shot {shot}: MiniMax H3 forbids a reference video combined "
                    "with first-frame or last-frame mode"
                ),
                shot=shot,
            ))
    return rows


def mutex_part(
    provider: str | None,
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None = None,
) -> dict[str, object]:
    """Pre-render part. Engaged only for Veo 3.1 and MiniMax H3."""
    if canonical_mutex_provider(provider) is None:
        return {"engaged": False, "diagnostics": []}
    return {"engaged": True, "diagnostics": mutex_diagnostics(provider, frames, selected)}
