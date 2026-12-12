"""Content binding for a successful, shot-specific board check."""

from __future__ import annotations

from pathlib import Path

from kubrick.gates.board_image_plan import (
    board_source,
    identity_threshold_for,
    identity_views,
    lock_questions,
    on_screen,
)
from kubrick.plan.storyboard import characters_of
from kubrick.qc.board_pixels import ImageUnreadable, file_sha256
from kubrick.runtime.runtime_identity import value_digest as fingerprint

VERSION = "board-check/2"


def scoped_document(document, frame):
    from kubrick.plan.lock_positive_lines import lock_applies

    locks = [
        x
        for x in document.get("locks", [])
        if isinstance(x, dict) and lock_applies(document, frame, x)
    ]
    return {**document, "locks": locks}


def binding(document, frame, shot, root, config):
    path, _, _ = board_source(frame, root)
    if path is None:
        return None
    document = scoped_document(document, frame)
    table = characters_of(document)
    cast = on_screen(frame, list(table))
    references, questions, thresholds = {}, {}, {}
    for name in cast:
        spec = table[name]
        views = identity_views(spec, root)
        references[name] = [spec.get("ref_pack"), [file_sha256(p) for p in views]]
        questions[name] = lock_questions(document, name, spec)
        thresholds[name] = identity_threshold_for(document, spec, config.get("threshold"))
    current = {k: v for k, v in frame.items() if k not in ("board_receipt", "board_evidence")}
    recorded = config.get("answers_path")
    current_answers = file_sha256(recorded) if recorded else None
    return {
        "answers_sha256": current_answers,
        "version": VERSION,
        "shot": shot,
        "board_sha256": file_sha256(path),
        "frame": fingerprint(current),
        "lock_set": fingerprint([questions, document.get("locks")]),
        "ref_pack": fingerprint(references),
        "configuration": fingerprint([config, thresholds, document.get("board_image_gate")]),
    }


def matches(document, frame, lock_id, owner=None):
    receipt = frame.get("board_receipt")
    if not isinstance(receipt, dict) or receipt.get("status") != "PASS" or receipt.get("opt_out"):
        return False
    shot = frame.get("shot_id") or frame.get("frame_id")
    checks = receipt.get("checks", [])
    if not isinstance(checks, list) or not checks or any(
            not isinstance(c, dict) or c.get("status") not in {"PASS", "WARN"} for c in checks):
        return False
    matching = [
        c
        for c in checks
        if c.get("check") == "lock_detail"
        and c.get("lock_id") == lock_id
        and (owner is None or owner == c.get("character"))
    ]
    if not matching or any(c.get("status") != "PASS" for c in matching):
        return False
    try:
        config = receipt["config"]
        current = binding(document, frame, shot, Path(receipt["base_dir"]), config)
        return (
            current is not None
            and current == receipt.get("inputs")
            and (fingerprint([current, checks]) == receipt.get("digest"))
        )
    except (KeyError, OSError, ImageUnreadable, TypeError, ValueError):
        return False
