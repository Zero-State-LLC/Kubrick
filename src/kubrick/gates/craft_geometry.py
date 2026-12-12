"""180-degree camera-axis check.

The side of a camera is the sign of the 2D cross product of the action axis
and the camera vector. A camera within the corridor of the axis line has side
0 and cannot form a cross. No pixels and no network.
"""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence

from kubrick.gates.craft_diag import diagnostic
from kubrick.plan.storyboard import frame_id, shot_labels

DEFAULT_CORRIDOR_DEGREES = 8.0


def _point(value: object) -> tuple[float, float] | None:
    if isinstance(value, Sequence) and not isinstance(value, (str, bytes)) and len(value) == 2:
        x, y = value[0], value[1]
        if isinstance(x, (int, float)) and isinstance(y, (int, float)):
            if isinstance(x, bool) or isinstance(y, bool):
                return None
            return float(x), float(y)
    return None


def _axis_block(frame: Mapping[str, object]) -> Mapping[str, object] | None:
    raw = frame.get("camera_axis")
    if isinstance(raw, Mapping):
        return raw
    return None


def _pair(
    block: Mapping[str, object], document: Mapping[str, object], key_a: str, key_b: str,
) -> tuple[tuple[float, float] | None, tuple[float, float] | None]:
    shared = document.get("action_axis")
    source: Mapping[str, object] = block
    if key_a not in block and isinstance(shared, Mapping):
        source = shared
    return _point(source.get(key_a)), _point(source.get(key_b))


def _corridor(document: Mapping[str, object]) -> tuple[float | None, dict[str, object] | None]:
    raw = document.get("camera_axis_corridor_degrees")
    if raw is None:
        return DEFAULT_CORRIDOR_DEGREES, None
    if isinstance(raw, bool) or not isinstance(raw, (int, float)) or float(raw) < 0:
        return None, diagnostic(
            "AXIS_CORRIDOR_INVALID",
            "camera_axis_corridor_degrees must be a number of degrees, zero or greater",
        )
    return float(raw), None


def _side(
    camera: tuple[float, float],
    origin: tuple[float, float],
    axis: tuple[float, float],
    corridor: float,
) -> tuple[int | None, str | None]:
    ax, ay = axis[0] - origin[0], axis[1] - origin[1]
    cx, cy = camera[0] - origin[0], camera[1] - origin[1]
    if ax == 0.0 and ay == 0.0:
        return None, "AXIS_DEGENERATE"
    if cx == 0.0 and cy == 0.0:
        return 0, None
    cross = ax * cy - ay * cx
    dot = ax * cx + ay * cy
    angle = abs(math.degrees(math.atan2(cross, dot)))
    to_line = min(angle, 180.0 - angle)
    if to_line <= corridor + 1e-9:
        return 0, None
    return (1 if cross > 0 else -1), None


def _motivated(frame: Mapping[str, object], block: Mapping[str, object]) -> bool:
    if block.get("motivated") is True or block.get("axis_bridge") is True:
        return True
    return frame.get("axis_change") is True


def _selected(frame: Mapping[str, object], index: int, selected: set[str] | None) -> bool:
    if selected is None:
        return True
    return bool(shot_labels(frame, index) & selected)


def axis_part(
    document: Mapping[str, object],
    frames: Sequence[Mapping[str, object]],
    selected: set[str] | None = None,
) -> dict[str, object]:
    """Axis diagnostics for adjacent frames. Unset ``camera_axis`` is not engaged."""
    indexed = list(enumerate(frames, start=1))
    if not any(_axis_block(frame) is not None for _, frame in indexed):
        return {"engaged": False, "diagnostics": []}
    corridor, corridor_error = _corridor(document)
    if corridor_error is not None or corridor is None:
        return {
            "engaged": True,
            "diagnostics": [corridor_error] if corridor_error is not None else [],
        }
    rows: list[dict[str, object]] = []
    placed: list[tuple[str, int | None, str | None, bool]] = []
    for index, frame in indexed:
        shot = frame_id(frame, index)
        block = _axis_block(frame)
        if block is None:
            placed.append((shot, None, "AXIS_VECTOR_MISSING", False))
            continue
        camera = _point(block.get("camera"))
        origin, axis = _pair(block, document, "axis_a", "axis_b")
        if camera is None or origin is None or axis is None:
            placed.append((shot, None, "AXIS_VECTOR_MISSING", _motivated(frame, block)))
            continue
        side, code = _side(camera, origin, axis, corridor)
        placed.append((shot, side, code, _motivated(frame, block)))
    for index, frame in indexed:
        if not _selected(frame, index, selected):
            continue
        shot, side, code, _motivated_shot = placed[index - 1]
        if code is not None or side is None:
            rows.append(diagnostic(
                code or "AXIS_VECTOR_MISSING",
                f"shot {shot} has no usable camera-axis vectors",
                shot=shot,
            ))
            continue
        if index == 1:
            continue
        prev_shot, prev_side, prev_code, _prev_motivated = placed[index - 2]
        if prev_code is not None or prev_side is None:
            rows.append(diagnostic(
                prev_code or "AXIS_VECTOR_MISSING",
                (
                    f"shot {prev_shot} has no usable camera-axis vectors, "
                    f"so the cut into {shot} is not computable"
                ),
                shot=shot,
            ))
            continue
        if prev_side != 0 and side != 0 and prev_side != side and not _motivated_shot:
            rows.append(diagnostic(
                "AXIS_CROSS_UNMOTIVATED",
                f"shots {prev_shot} and {shot} cross the camera axis with no motivation",
                shot=shot,
            ))
    return {"engaged": True, "diagnostics": rows}
