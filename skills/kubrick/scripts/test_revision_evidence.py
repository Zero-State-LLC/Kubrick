"""Regression tests for artifact-scoped storyboard revisions."""

import copy
import sys
from pathlib import Path
from typing import Any

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
from kubrick.adapters.adapt_keyframe import adapt_keyframe_packet  # noqa: E402
from kubrick.plan.revision_evidence import ARTIFACTS  # noqa: E402
from kubrick.plan.shot_intent import compile_review  # noqa: E402


def case(count=3, *, chain=True):
    frames: list[dict[str, Any]] = [{"frame_id": f"shot-{i}"} for i in range(count)]
    packet = {
        "shots": [
            {"imagePrompt": "still", "videoPrompt": "hold", "durationSeconds": 4}
            for _ in frames
        ]
    }
    state = {"graph_id": "graph", "frames": frames}
    brief = {
        "shot_contract": {
            f["frame_id"]: {
                "facts": [{"field": "node_states", "key": "subject", "value": "still"}],
                "depends_on": [frames[i - 1]["frame_id"]] if chain and i else [],
            }
            for i, f in enumerate(frames)
        }
    }
    for f in frames:
        f.update(node_states={"subject": "still"}, object_states={})
    return brief, state, packet


def rechecks(review):
    return {row["shot_id"]: row["artifacts"] for row in review["recheck"]}


def reasons(review):
    return {row["shot_id"]: row["reasons"] for row in review["recheck"]}


@pytest.mark.parametrize("field, value", [("durationSeconds", 6), ("videoPrompt", "pan")])
def test_keyframe_take_changes_keep_boards_and_propagate(field, value):
    brief, state, packet = case()
    before = compile_review(brief, state, packet)
    assert not before["errors"]
    revised = copy.deepcopy(packet)
    revised["shots"][1][field] = value
    edited = compile_review(brief, state, revised, previous=before)
    clean = compile_review(brief, state, revised)

    affected = ["provider_packet", "take", "editorial"]
    assert rechecks(edited) == {"shot-1": affected, "shot-2": affected}
    assert reasons(edited) == {"shot-1": dict.fromkeys(affected, "direct"),
                               "shot-2": dict.fromkeys(affected, "upstream")}
    assert edited["shots"] == clean["shots"]
    assert edited["shots"][0] == before["shots"][0]
    assert not compile_review(brief, state, revised, previous=edited)["recheck"]


def test_editorial_input_only_changes_editorial_key():
    brief, state, packet = case()
    before = compile_review(brief, state, packet)
    packet["shots"][1]["title"] = "Updated slate"
    edited = compile_review(brief, state, packet, previous=before)
    assert rechecks(edited) == {"shot-1": ["editorial"], "shot-2": ["editorial"]}


def test_local_carrier_tracks_bytes_and_ignores_location(tmp_path):
    brief, state, packet = case(chain=False)
    draft = tmp_path / "board.png"
    moved = tmp_path / "board-renamed.png"
    plan = {"frames": [{"frame_id": "shot-1", "board_image": draft.name}]}
    missing = compile_review(brief, state, packet, plan=plan, asset_base=tmp_path)
    draft.write_bytes(b"first image")
    before = compile_review(brief, state, packet, previous=missing, plan=plan, asset_base=tmp_path)
    assert rechecks(before) == {"shot-1": list(ARTIFACTS)}
    draft.rename(moved)
    plan["frames"][0]["board_image"] = moved.name
    same = compile_review(brief, state, packet, previous=before, plan=plan, asset_base=tmp_path)
    assert same["shots"] == before["shots"] and not same["recheck"]
    moved.write_bytes(b"repainted image")
    edited = compile_review(brief, state, packet, previous=before, plan=plan, asset_base=tmp_path)
    assert rechecks(edited) == {"shot-1": list(ARTIFACTS)}


def test_external_path_cannot_supply_project_bytes(tmp_path):
    brief, state, packet = case(chain=False)
    project = tmp_path / "project"
    project.mkdir()
    outside = tmp_path / "outside.png"
    outside.write_bytes(b"outside")
    plan = {"frames": [{"frame_id": "shot-1", "board_image": "../outside.png"}]}
    before = compile_review(brief, state, packet, plan=plan, asset_base=project)
    outside.write_bytes(b"repainted outside")
    after = compile_review(brief, state, packet, previous=before, plan=plan, asset_base=project)
    assert not after["recheck"]


def test_keyframe_join_binds_source_take_without_explicit_dependency():
    brief, state, _ = case(chain=False)
    frames = [dict(frame_id=f["frame_id"], prompt="still", duration_seconds=4)
              for f in state["frames"]]
    frames[1]["join"] = {"chain_from": "shot-0", "at_seconds": 1.5}
    neutral = {"frames": frames, "validation": {"status": "VALID"}}
    packet = adapt_keyframe_packet(neutral)
    public_shots = packet["shots"]
    assert isinstance(public_shots, list)
    assert public_shots[1]["startImage"] == {"sourceFrame": "shot-0", "atSeconds": 1.5}
    before = compile_review(brief, state, packet)
    frames[0]["duration_seconds"] = 6
    edited = compile_review(brief, state, adapt_keyframe_packet(neutral), previous=before)
    assert not edited["errors"]
    assert reasons(edited) == {
        "shot-0": dict.fromkeys(("provider_packet", "take", "editorial"), "direct"),
        "shot-1": dict.fromkeys(ARTIFACTS, "upstream"),
    }
    frames[1]["join"]["at_seconds"] = 2
    resampled = compile_review(brief, state, adapt_keyframe_packet(neutral), previous=edited)
    assert reasons(resampled) == {"shot-1": dict.fromkeys(ARTIFACTS, "direct")}


@pytest.mark.parametrize("source", ["shot-2", "unknown"])
def test_keyframe_join_requires_an_earlier_source(source):
    brief, state, packet = case(chain=False)
    packet["shots"][1]["startImage"] = {"sourceFrame": source}
    review = compile_review(brief, state, packet)
    assert review["errors"] == [
        f"shot-1: startImage.sourceFrame {source!r} must name an earlier frame"
    ]


@pytest.mark.parametrize("field", ["continuity_rules", "prohibited_resets"])
def test_non_keyframe_shared_continuity_is_an_artifact_input(field):
    brief, state, _ = case(chain=False)
    packet: dict[str, Any] = {
        "frames": [dict(frame_id=f["frame_id"], prompt="still") for f in state["frames"]]
    }
    before = compile_review(brief, state, packet)
    packet["shared_latent_graph"] = {field: ["keep the exit clear"]}
    revised = compile_review(brief, state, packet, previous=before)
    assert reasons(revised) == {
        f["frame_id"]: dict.fromkeys(ARTIFACTS, "direct") for f in state["frames"]
    }


def test_legacy_and_removal():
    brief, state, packet = case(chain=False)
    before = compile_review(brief, state, packet)
    legacy = {"shots": [{"shot_id": s["shot_id"], "evidence_key": s["evidence_key"]}
                        for s in before["shots"]]}
    del brief["shot_contract"]["shot-1"]
    del state["frames"][1]
    del packet["shots"][1]
    edited = compile_review(brief, state, packet, previous=before)
    assert edited["removed"] == ["shot-1"]
    assert not edited["recheck"]
    checked = compile_review(brief, state, packet, previous=legacy)
    assert checked["removed"] == ["shot-1"]
    assert rechecks(checked) == {shot: list(ARTIFACTS) for shot in ("shot-0", "shot-2")}
    assert reasons(checked) == {
        shot: dict.fromkeys(ARTIFACTS, "legacy") for shot in ("shot-0", "shot-2")
    }
    assert reasons(compile_review(brief, state, packet, previous={"shots": []})) == {
        shot: dict.fromkeys(ARTIFACTS, "added") for shot in ("shot-0", "shot-2")
    }


@pytest.mark.parametrize("chain, scheduled", [(False, 1), (True, 100)])
def test_dependency_scope_at_one_hundred_shots(chain, scheduled):
    brief, state, packet = case(100, chain=chain)
    before = compile_review(brief, state, packet)
    packet["shots"][0]["durationSeconds"] = 6
    edited = compile_review(brief, state, packet, previous=before)
    assert len(edited["recheck"]) == scheduled
    assert sum(len(row["artifacts"]) for row in edited["recheck"]) == scheduled * 3


def test_keyframe_cut_range_change_rechecks_editorial_with_same_generated_shots():
    brief, state, _ = case()
    frames = [
        dict(frame_id=frame["frame_id"], prompt="still", duration_seconds=4)
        for frame in state["frames"]
    ]
    frames[1]["join"] = {"chain_from": "shot-0"}
    neutral = {"frames": frames, "validation": {"status": "VALID"}}
    packet = adapt_keyframe_packet(neutral)
    before = compile_review(brief, state, packet, plan=neutral)

    frames[1].update(duration_seconds=6, opens_with="exits")
    retimed = adapt_keyframe_packet(neutral)
    assert packet["shots"] == retimed["shots"]
    assert packet["cut_list"][1] == {
        "shot": "shot-1", "source_in": 1.6, "source_out": 5.6,
        "planned_seconds": 4.0, "generated_seconds": 6.0,
    }
    assert retimed["cut_list"][1] == {
        "shot": "shot-1", "source_in": 0.0, "source_out": 6.0,
        "planned_seconds": 6.0, "generated_seconds": 6.0,
    }
    edited = compile_review(brief, state, retimed, previous=before, plan=neutral)
    clean = compile_review(brief, state, retimed, plan=neutral)
    assert edited["shots"] == clean["shots"]
    assert reasons(edited) == {"shot-1": {"editorial": "direct"},
                               "shot-2": {"editorial": "upstream"}}

    # Version 2 never hashed a cut range, even when its provider packet had one.
    prior_packet = {key: value for key, value in packet.items() if key != "cut_list"}
    legacy = compile_review(brief, state, prior_packet, plan=neutral)
    legacy["evidence_key_version"] = "shot-artifacts/2"
    migrated = compile_review(brief, state, retimed, previous=legacy, plan=neutral)
    assert migrated["shots"] == clean["shots"]
    assert reasons(migrated) == {
        shot["shot_id"]: {"editorial": "legacy"} for shot in legacy["shots"]
    }
    for old, new in zip(legacy["shots"], migrated["shots"]):
        for artifact in ("provider_packet", "board", "take"):
            assert old["artifact_keys"][artifact] == new["artifact_keys"][artifact]
    assert not compile_review(brief, state, retimed, previous=migrated, plan=neutral)["recheck"]
