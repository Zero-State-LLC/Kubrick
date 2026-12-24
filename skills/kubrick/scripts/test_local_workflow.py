"""Installed-style review, grouped holdout mechanics and opt-in real media tests."""

import copy
import json
import os
import shutil
import subprocess
import sys
from fractions import Fraction
from pathlib import Path

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))
from kubrick.adapters.adapt_provider import adapt  # noqa: E402
from kubrick.gates.hold_scope import holds_for_prompt  # noqa: E402
from kubrick.plan.shot_intent import compile_review  # noqa: E402
from kubrick.qc.benchmark import freeze, score  # noqa: E402
from kubrick.qc.local_media import LocalRunner, observation_frames, sample  # noqa: E402
from kubrick.qc.take_qc import score_full  # noqa: E402
from kubrick.runtime.filmmaker_review import build, export_otio  # noqa: E402

DEMO = ROOT / "examples/local-review"
AUTH = ROOT / "examples/authority-transfer-storyboard"
MEDIA = pytest.mark.skipif(os.environ.get("KUBRICK_TEST_MEDIA") != "1", reason="opt-in media job")


def compile_scene(folder, plan, dest, provider="grok-imagine", brief=None):
    args = [
        sys.executable,
        str(ROOT / "scripts/kubrick.py"),
        "do",
        "compile",
        "--brief",
        str(brief or folder / "brief.yaml"),
        "--mode",
        "storyboard",
        "--storyboard-plan",
        str(plan),
        "--provider",
        provider,
        "--out",
        str(dest),
    ]
    if (folder / "symbolic-ledger.yaml").exists():
        args += ["--ledger", str(folder / "symbolic-ledger.yaml")]
    return subprocess.run(args, capture_output=True, text=True, cwd=dest.parent)


@pytest.fixture(scope="module")
def compiled(tmp_path_factory):
    root = tmp_path_factory.mktemp("compiled")
    dest = root / "compile"
    done = compile_scene(AUTH, AUTH / "storyboard-plan.yaml", dest)
    assert done.returncode == 0, done.stdout + done.stderr
    return dest


def test_providers_preserve_locked_facts(compiled):
    state = yaml.safe_load((compiled / "storyboard-symbolic-state.yaml").read_text())
    plan = yaml.safe_load((AUTH / "storyboard-plan.yaml").read_text())
    neutral = yaml.safe_load((compiled / "model-adapter-packet.yaml").read_text())
    neutral["provider"] = "generic"
    for provider in ("generic", "grok-imagine", "flux", "sd3", "midjourney", "keyframe"):
        packet = adapt(neutral, provider)
        review = compile_review(plan, state, packet)
        assert not review["errors"], (provider, review)
    revised = copy.deepcopy(state)
    revised["frames"][0]["node_states"]["observed_3"] = "opening to subordinate"
    before = compile_review(plan, state)
    after = compile_review(plan, revised, previous=before)
    assert after["errors"][0].startswith("frame-001: node_states.observed_3")
    assert len(after["recheck"]) == 3
    independent = copy.deepcopy(plan)
    independent["shot_contract"]["frame-003"]["depends_on"] = []
    after = compile_review(independent, revised, previous=compile_review(independent, state))
    assert [s["shot_id"] for s in after["recheck"]] == ["frame-001", "frame-002"]


def test_contrasting_and_ambiguous(tmp_path):
    folder = ROOT / "examples/signal-lantern"
    plan = folder / "storyboard-plan.yaml"
    done = compile_scene(folder, plan, tmp_path / "lantern", "flux")
    assert done.returncode == 0, done.stdout
    doc = yaml.safe_load(plan.read_text())
    assert holds_for_prompt(doc["holds"], {"location": "stairwell"}) == doc["holds"]
    assert holds_for_prompt(doc["holds"], {"location": "lantern room"}) == []
    ambiguous = compile_scene(
        folder, plan, tmp_path / "ambiguous", brief=folder / "ambiguous-brief.yaml"
    )
    assert (
        ambiguous.returncode != 0
        and "window: missing motif_ownership.observed_2" in ambiguous.stdout
    )


def test_review_moves_and_round_trips(compiled, tmp_path):
    dest = tmp_path / "review"
    report = build(compiled / "compile-receipt.json", DEMO / "observations.json", dest)
    rows = report["shots"]
    assert [s["decision"] for s in rows] == ["proceed", "review", "repair"]
    assert "identity" in str(rows[1]["missing"])
    assert rows[2]["issues"][0]["failed_samples"] == [2, 3.75]
    assert "mask" in rows[2]["issues"][0]["repair"]
    moved = tmp_path / "portable bundle"
    dest.rename(moved)
    assert (moved / "index.html").is_file()
    for row in rows:
        assert (moved / row["image"]).is_file()
        if "media" in row:
            assert (moved / row["media"]).is_file()


@MEDIA
@pytest.mark.parametrize("opt_in", [{"ffmpeg": True}, {"opt_in": {"ffmpeg": True}}])
def test_installed_review_measures_opted_in_media(compiled, tmp_path, opt_in):
    project = tmp_path / "project"
    shutil.copytree(DEMO, project)
    observation = project / "observations.json"
    evidence = json.loads(observation.read_text(encoding="utf-8"))
    evidence["shots"]["frame-003"]["take"].update(opt_in)
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    review = build(compiled / "compile-receipt.json", observation, tmp_path / "review")
    row = review["shots"][2]
    assert row["board"]["take_measurement"]["frames"]
    assert row["decision"] == "repair"


def test_otio_offsets_and_missing(compiled, tmp_path):
    otio = pytest.importorskip("opentimelineio")
    dest = tmp_path / "review"
    rows = build(compiled / "compile-receipt.json", DEMO / "observations.json", dest)["shots"]
    rows[2]["trim"] = 12
    rows[2]["duration_frames"] = 78
    rows[2]["issues"].append({"defect_code": "identity", "t_start": None, "t_end": None})
    export_otio(rows, dest / "picture.otio")
    moved = tmp_path / "new location"
    dest.rename(moved)
    track = otio.adapters.read_from_file(str(moved / "picture.otio")).tracks[0]
    assert [c.name for c in track] == [r["shot_id"] for r in rows]
    assert isinstance(track[0].media_reference, otio.schema.MissingReference)
    clip = track[2]
    assert (moved / clip.media_reference.target_url).is_file()
    rate = float(Fraction(24000, 1001))
    assert clip.source_range.start_time.value == 12 and clip.duration().value == 78
    assert clip.duration().rate == pytest.approx(rate)
    (marker,) = clip.markers
    assert marker.marked_range.start_time.value == pytest.approx(2 * rate)
    assert marker.marked_range.duration.value == pytest.approx(1.75 * rate)
    assert list(clip.metadata["kubrick"]["untimed"]) == ["identity"]


def test_holdout_mechanics():
    data = json.loads((DEMO / "benchmark.json").read_text())
    frozen = freeze(data)
    preds = json.loads((DEMO / "predictions.json").read_text())
    result = score(frozen, preds)
    s = result["overall"]
    assert (s["clean"], s["critical"], s["confirmed"], s["missed"]) == (3, 3, 1, 2)
    assert s["blocked_abstentions"] == 2 and s["clean_blocks"] == 1
    assert result["pilot_result"] == "unvalidated"
    assert result["by"]["view"]["visible"]["cases"] >= 1
    with pytest.raises(ValueError, match="unverified prediction"):
        contradictory = copy.deepcopy(preds)
        next(r for r in contradictory["results"] if r["status"] == "unverified")["blocks"] = False
        score(frozen, contradictory)
    with pytest.raises(ValueError, match="project crosses split"):
        bad = copy.deepcopy(data)
        bad["cases"][0]["split"] = "tuning"
        freeze(bad)
    with pytest.raises(ValueError, match="freeze digest"):
        frozen["manifest"]["judge_configuration"]["decision_threshold"] = 0.25
        score(frozen, preds)


@MEDIA
def test_decode_known_pixels_and_runner(tmp_path):
    report = sample(DEMO, Path("colors.mp4"), tmp_path, [2], [3.4])
    frames = list(observation_frames(report, tmp_path))
    assert frames[0].image.pixel(0, 0)[0] > 240
    assert frames[-1].image.pixel(0, 0)[2] > 240
    assert frames[-1].t == 3.75
    assert any(f.t == 3.25 for f in frames)
    assert sample(DEMO, Path("colors.mp4"), tmp_path, [2], [3.4]) == report
    with pytest.raises(ValueError):
        sample(DEMO, Path("../outside.mp4"), tmp_path)
    runner = LocalRunner(DEMO, "colors.mp4", tmp_path)
    full = score_full(
        {"duration_seconds": 4, "ffmpeg": True, "frames": [{"t": 0, "edge_cut": False}]},
        runner=runner,
    )
    assert full["ffmpeg"]["state"] == "computed" and runner.observation["frames"]
    # The red to blue cut is at two seconds. The expected cut at one is absent.
    result = runner([{"kind": "scene_detect", "cuts": [1.0, 2.0],
                      "threshold": 0.3, "tolerance": 0.1}])
    assert result["defects"] == [
        {"defect_code": "missing_scene_cut", "t_start": 1.0, "t_end": 1.0}
    ]


@MEDIA
def test_variable_rate_rotated_short_and_audio_only(tmp_path):
    exe = shutil.which("ffmpeg")
    assert exe

    def encode(*args):
        subprocess.run([exe, "-nostdin", "-v", "error", *map(str, args)], check=True, timeout=30)

    clip = tmp_path / "vfr.mp4"
    encode(
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=64x32:rate=10:duration=0.6",
        "-vf",
        "setpts=if(lt(N\\,3)\\,N\\,2*N)/(10*TB)",
        "-fps_mode",
        "vfr",
        "-c:v",
        "libx264",
        clip,
    )
    rotated = tmp_path / "rotated.mp4"
    options = subprocess.run([exe, "-hide_banner", "-h", "full"], capture_output=True).stdout
    if b"-display_rotation" in options:
        encode("-display_rotation", "90", "-i", clip, "-c", "copy", rotated)
    else:
        encode("-i", clip, "-c", "copy", "-metadata:s:v:0", "rotate=90", rotated)
    cache = tmp_path / "cache"
    result = sample(tmp_path, rotated, cache, [0.4], [])
    f = next(observation_frames(result, cache))
    assert (f.image.width, f.image.height) == (32, 64)
    assert (
        next(r["actual_seconds"] for r in result["frames"] if r["requested_seconds"] == 0.4) == 0.2
    )
    sound = tmp_path / "audio.mp4"
    encode("-f", "lavfi", "-i", "sine=duration=0.2", "-c:a", "aac", sound)
    with pytest.raises(ValueError, match="no usable video"):
        sample(tmp_path, sound, cache)


def test_judged_hold_reaches_editorial_marker(tmp_path):
    from test_hold_vision import FRAMES, HOLDS, Table, judge_holds
    from test_workflow_qc_regressions import _case

    from kubrick.qc.edit_route import route

    otio = pytest.importorskip("opentimelineio")
    graded = judge_holds(HOLDS[:1], FRAMES, Table({(k, "Silicon hands?"): "no" for k in "ab"}))
    report = score_full(dict(_case("v09-t2"), vlm=graded["vlm"]))
    (proposal,) = route(report)["routes"]
    assert (proposal["t_start"], proposal["t_end"], proposal["failed_samples"]) == (2, 4, [2, 4])
    export_otio(
        [
            {
                "shot_id": "v09-t2",
                "rate": "24",
                "duration_frames": 120,
                "trim": 0,
                "decision": "review",
                "issues": report["defects"],
            }
        ],
        tmp_path / "hold.otio",
    )
    (marker,) = otio.adapters.read_from_file(str(tmp_path / "hold.otio")).tracks[0][0].markers
    assert marker.marked_range.start_time.value == marker.marked_range.duration.value == 48
    assert list(marker.metadata["kubrick"]["failed_samples"]) == [2, 4]


def test_board_resume_and_crop_comparison(tmp_path):
    from test_board_image_gate import FIXTURES, HistogramEmbedder, _fixture_plan, gate

    plan = _fixture_plan()
    embedder = HistogramEmbedder()
    config = dict(
        shots={"01"},
        base_dir=FIXTURES,
        answers_path=str(FIXTURES / "judge-answers.json"),
        embedder=embedder,
        cache_dir=tmp_path,
        check_version="fixture/1",
    )
    original = gate.check_board_images(plan, **config)
    calls = embedder.calls
    assert original["status"] == "PASS" and calls > 0
    repeat = gate.check_board_images(plan, **config)
    assert repeat["receipts"] == original["receipts"] and embedder.calls == calls
    config["check_version"] = "fixture/2"
    assert gate.check_board_images(plan, **config)["status"] == "PASS"
    assert embedder.calls > calls
    cropped = gate.check_board_images(plan, **config, head_detector=lambda image, name: None)
    assert "BOARD_IDENTITY_UNVERIFIED" in json.dumps(cropped)
    details = [row for row in cropped["checks"] if row["check"] == "lock_detail"]
    assert details and all(row["crop"] == "full_frame" for row in details)


@pytest.mark.parametrize("change", ["board", "reference", "lock", "answers", "detector", "shot"])
def test_bound_receipt_invalidates_when_inputs_change(tmp_path, change):
    from test_board_image_gate import FIXTURES, HistogramEmbedder, gate

    from kubrick.gates.board_receipt import matches

    assets = tmp_path / "project"
    shutil.copytree(FIXTURES, assets)
    plan = yaml.safe_load((assets / "plan.yaml").read_text(encoding="utf-8"))
    frame = plan["frames"][0]
    answers = assets / "judge-answers.json"
    report = gate.check_board_images(
        plan, shots={"01"}, base_dir=assets, answers_path=str(answers), embedder=HistogramEmbedder()
    )
    lock = report["locks"][0]["lock_id"]
    frame["board_receipt"] = report["receipts"]["01"]
    assert matches(plan, frame, lock)
    if change == "board":
        shutil.copyfile(assets / "board-mismatch.png", assets / frame["board_image"])
    elif change == "reference":
        shutil.copyfile(assets / "board-mismatch.png", assets / "myslef-front.png")
    elif change == "lock":
        plan["characters"]["myslef"]["character_locks"].append("no badge on lanyard")
    elif change == "answers":
        answers.write_text(answers.read_text() + "\n")
    elif change == "detector":
        plan["board_image_gate"]["head_detector"] = "opencv-frontal"
    else:
        frame["shot_id"] = "later"
    assert not matches(plan, frame, lock)


@pytest.mark.parametrize("invalid", [
    {"duration_seconds": 0}, {"duration": -1}, {"durationSeconds": float("inf")},
    {"frame_id": "frame-001"}, {"join": {"chain_from": "frame-003"}},
    {"join": {"chain_from": "frame-001", "at_seconds": -1}},
])
def test_invalid_shot_receipt(tmp_path, invalid):
    plan = yaml.safe_load((AUTH / "storyboard-plan.yaml").read_text())
    plan["frames"][1].update(invalid)
    source = tmp_path / "plan.yaml"
    source.write_text(yaml.safe_dump(plan), encoding="utf-8")
    dest = tmp_path / "compile"
    result = compile_scene(AUTH, source, dest)
    assert result.returncode == 4 and "Traceback" not in result.stderr
    receipt = json.loads((dest / "compile-receipt.json").read_text(encoding="utf-8"))
    assert receipt["status"] == "NOT_COMPUTABLE"
    assert receipt["reason_vector"] == ["INVALID_SHOTS"]
    assert not (dest / "shot-review.json").exists()
