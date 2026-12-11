#!/usr/bin/env python3
"""Issue #106: cut must not inherit a previous start_frame lock carrier.

Offline. No paid call. Authored by qwen/qwen3-coder via OpenRouter.
"""
from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

from lock_carriers import carrier_for  # noqa: E402

HANDS = {"id": "silicon-hands", "kind": "material", "text": "silicon hands", "critical": True}

def test_join_cut_with_source_shot_inherited_start_frame_no_carrier() -> None:
    """Issue #106 Acceptance 1: join: 'cut' with start_frame that has source_shot 
    (inherited from previous) does NOT get carrier == 'start_frame'."""
    document = {"locks": [HANDS]}
    frame = {
        "frame_id": "test-frame",
        "join": "cut",
        "start_frame": {"asset": "prev_asset.png", "source_shot": "previous_shot"}
    }
    result = carrier_for(document, frame, "material", "silicon hands", None, HANDS)
    assert result["carrier"] != "start_frame"

def test_join_cut_with_inherited_true_start_frame_no_carrier() -> None:
    """Issue #106 Acceptance 2: join: 'cut' with start_frame inherited: true 
    does NOT get carrier == 'start_frame'."""
    document = {"locks": [HANDS]}
    frame = {
        "frame_id": "test-frame",
        "join": "cut",
        "start_frame": {"asset": "prev_asset.png", "inherited": True}
    }
    result = carrier_for(document, frame, "material", "silicon hands", None, HANDS)
    assert result["carrier"] != "start_frame"

def test_join_cut_with_source_shot_inherited_no_carrier() -> None:
    """Issue #106 Acceptance 3: join: {type: 'cut'} with source_shot inherited 
    start does NOT get carrier == 'start_frame'."""
    document = {"locks": [HANDS]}
    frame = {
        "frame_id": "test-frame",
        "join": {"type": "cut"},
        "start_frame": {"asset": "prev_asset.png", "source_shot": "previous_shot"}
    }
    result = carrier_for(document, frame, "material", "silicon hands", None, HANDS)
    assert result["carrier"] != "start_frame"

def _checked(join, inherited=False):
    from test_board_image_gate import FIXTURES, HistogramEmbedder, _fixture_plan, gate

    document = _fixture_plan()
    frames = document["frames"]
    assert isinstance(frames, list)
    frame = frames[0]
    frame["join"] = join
    frame["start_frame"] = {"asset": frame["board_image"], "inherited": inherited}
    result = gate.check_board_images(document, shots={"01"}, base_dir=FIXTURES,
                                     answers_path=str(FIXTURES / "judge-answers.json"),
                                     embedder=HistogramEmbedder())
    assert result["status"] == "PASS"
    frame["board_receipt"] = result["receipts"]["01"]
    lock_id = result["locks"][0]["lock_id"]
    return document, frame, lock_id


def test_cut_vs_chain_verified_board():
    for join, inherited, allowed in [({"chain_from": "prev"}, True, True),
                                     ("cut", True, False), ("cut", False, True)]:
        document, frame, lock = _checked(join, inherited)
        found = carrier_for(document, frame, "material", lock, "myslef")
        assert (found["carrier"] == "start_frame") == allowed


def test_changed_board_or_reference_invalidates_evidence():
    document, frame, lock = _checked("cut")
    def status():
        return carrier_for(document, frame, "material", lock, "myslef")["status"]
    assert status() == "verified"
    frame["board_image"] = "board-mismatch.png"
    assert status() == "unverified"
    frame["board_image"] = "board-match.png"
    document["characters"]["myslef"]["ref_pack"]["asset_hash"] += "-changed"
    assert status() == "unverified"
