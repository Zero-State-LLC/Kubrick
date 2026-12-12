"""Deterministic pre-render report for the shots about to be paid.

The report is SKIP when no craft field and no gated provider is present.
SKIP must not change a runbook payload. A blocking diagnostic is
NOT_COMPUTABLE and the caller must not build a spend figure. No network.
"""

from __future__ import annotations

from collections.abc import Mapping

from kubrick.gates.craft_budget import budget_part
from kubrick.gates.craft_diag import combine
from kubrick.gates.craft_geometry import axis_part
from kubrick.gates.provider_mutex import mutex_part
from kubrick.plan.cut_boundary import cut_boundary_part
from kubrick.plan.reference_slots import reference_slot_part
from kubrick.plan.scene_lock import scene_lock_part
from kubrick.plan.storyboard import frames_of


def evaluate_pre_render(
    document: Mapping[str, object],
    *,
    provider: str | None = None,
    shots: set[str] | None = None,
) -> dict[str, object]:
    """Run every engaged craft check.

    ``shots`` limits which shot-level findings block. Earlier frames stay in
    the list so an axis pair and a prop identity still have their left-hand shot.
    """
    frames = frames_of(document)
    return combine((
        axis_part(document, frames, shots),
        budget_part(document, frames, shots),
        mutex_part(provider, frames, shots),
        scene_lock_part(document, frames, shots),
        reference_slot_part(document),
        cut_boundary_part(frames, shots),
    ))
