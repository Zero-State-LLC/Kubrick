"""Compiled prompt text for lock carriers. #133 review follow-up to issue #107."""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from kubrick.plan.lock_evidence import positive_omitted as positive_omitted


def compiled_prompt_text(document: Mapping[str, object]) -> dict[str, str]:
    """Compile once per request, after carrier warnings have been separated."""
    if not isinstance(document.get("locks"), Sequence):
        return {}
    from kubrick.prompts.storyboard_prompts import shots_from_document

    shots = shots_from_document(document)
    found: dict[str, str] = {}
    for shot in shots:
        prompt = shot.get("prompt")
        if isinstance(prompt, str):
            found[str(shot.get("shot_id"))] = prompt
    return found
