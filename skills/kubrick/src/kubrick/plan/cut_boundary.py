"""Cut-boundary rules for hard cuts and clip extensions.

A hard cut must not start on the previous shot's last frame. Tail-frame
chaining is allowed for a continuous single move, or when a wipe or a
foreground mask hides the join. An extension requires a settled last frame.
No network.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.gates.craft_diag import diagnostic
from kubrick.plan.storyboard import frame_field, frame_id, shot_labels

_HARD = frozenset({"cut", "hard_cut", "hard-cut", "hard"})
_CONTINUOUS = frozenset({"continuous", "move", "single_move", "single-move"})
_MASKED = frozenset({"wipe", "foreground"})
_SETTLED = frozenset({"settled", "still", "hold"})
_MOVING = frozenset({"mid_motion", "mid-motion", "moving"})


def _text(value: object) -> str:
    return value.strip().casefold() if isinstance(value, str) else ""


def _selected(frame: Mapping[str, object], index: int, selected: set[str] | None) -> bool:
    if selected is None:
        return True
    return bool(shot_labels(frame, index) & selected)


def _hard_cut(frame: Mapping[str, object]) -> bool:
    transition = _text(frame_field(frame, "transition"))
    if transition in _HARD or transition.replace("-", "_") in {"hard_cut"}:
        return True
    join = frame_field(frame, "join")
    if _text(join) in _HARD:
        return True
    if isinstance(join, Mapping):
        mode = _text(join.get("mode") or join.get("type"))
        if mode in _HARD:
            return True
    return False


def _exception(frame: Mapping[str, object]) -> bool:
    transition = _text(frame_field(frame, "transition")).replace("-", "_")
    if transition in _CONTINUOUS or transition == "wipe":
        return True
    mask = _text(frame_field(frame, "mask"))
    return mask in _MASKED


def _tail_chain(frame: Mapping[str, object]) -> bool:
    if frame_field(frame, "chain_from_last_frame") is True:
        return True
    source = _text(frame_field(frame, "start_source")).replace("-", "_")
    if source in {"previous_last", "last_frame", "previous_tail"}:
        return True
    start = frame_field(frame, "start_frame")
    if isinstance(start, Mapping):
        nested = _text(start.get("source") or start.get("chain")).replace("-", "_")
        if nested in {"previous_last", "last_frame", "previous_tail"}:
            return True
    return False


def _keyframe_restart(frame: Mapping[str, object]) -> bool:
    source = _text(frame_field(frame, "start_source")).replace("-", "_")
    return source in {"scene_keyframe", "locked_keyframe"}


def _extension(frame: Mapping[str, object]) -> bool:
    if frame_field(frame, "extend") is True or frame_field(frame, "extension") is True:
        return True
    return _text(frame_field(frame, "chain_mode")) == "extend"


def _settled(frame: Mapping[str, object]) -> str:
    """Return ``settled``, ``moving``, or ``missing``."""
    if frame_field(frame, "motion_settled") is True:
        return "settled"
    if frame_field(frame, "motion_settled") is False:
        return "moving"
    last = _text(frame_field(frame, "last_frame")).replace("-", "_")
    if last in _SETTLED:
        return "settled"
    if last in {item.replace("-", "_") for item in _MOVING}:
        return "moving"
    return "missing"


def _engaged(frame: Mapping[str, object]) -> bool:
    if _extension(frame) or _tail_chain(frame):
        return True
    transition = _text(frame_field(frame, "transition"))
    source = _text(frame_field(frame, "start_source"))
    return transition != "" or source != ""


def cut_boundary_diagnostics(
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None = None,
) -> list[dict[str, object]]:
    """Blocking cut-boundary diagnostics. Empty when no shot declares the fields."""
    rows: list[dict[str, object]] = []
    for index, frame in enumerate(frames, start=1):
        if not _engaged(frame) or not _selected(frame, index, selected):
            continue
        shot = frame_id(frame, index)
        if _tail_chain(frame) and not _exception(frame):
            rows.append(diagnostic(
                "BLIND_LAST_FRAME_CHAIN",
                (
                    f"shot {shot} chains from the previous last frame without a continuous "
                    "move or a wipe or foreground mask; restart from a locked scene keyframe"
                ),
                shot=shot,
            ))
        elif (
            _hard_cut(frame)
            and _text(frame_field(frame, "start_source"))
            and not _keyframe_restart(frame)
            and not _exception(frame)
            and not _tail_chain(frame)
        ):
            rows.append(diagnostic(
                "CUT_RESTART_REQUIRED",
                f"shot {shot} is a hard cut and must restart from a locked scene keyframe",
                shot=shot,
            ))
        if not _extension(frame):
            continue
        state = _settled(frame)
        if state == "settled":
            continue
        if state == "moving":
            rows.append(diagnostic(
                "MID_MOTION_EXTENSION",
                f"shot {shot} extends from a mid-motion last frame; the last frame must be settled",
                shot=shot,
            ))
        else:
            rows.append(diagnostic(
                "LAST_FRAME_UNSETTLED",
                f"shot {shot} extends without a settled last frame",
                shot=shot,
            ))
    return rows


def cut_boundary_part(
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None = None,
) -> dict[str, object]:
    """Pre-render part. Engaged when any frame declares a cut-boundary field."""
    if not any(_engaged(frame) for frame in frames):
        return {"engaged": False, "diagnostics": []}
    return {"engaged": True, "diagnostics": cut_boundary_diagnostics(frames, selected)}
