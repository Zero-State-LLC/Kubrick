"""Portable shot review evidence and editor decisions through the public workflow."""

import hashlib
import json
import shutil
import subprocess
import sys

import pytest
import test_local_workflow as workflow

from kubrick.runtime.filmmaker_review import build  # noqa: E402

compiled = workflow.compiled


@pytest.fixture
def project(tmp_path):
    directory = tmp_path / "project"
    shutil.copytree(workflow.DEMO, directory)
    observation = directory / "observations.json"
    return observation, json.loads(observation.read_text(encoding="utf-8"))


@pytest.mark.parametrize("problem", ["omitted", "stale", "missing file"])
def test_visual_board_evidence_is_required(compiled, tmp_path, project, problem):
    observation, evidence = project
    shot = evidence["shots"]["frame-001"]
    if problem == "omitted":
        del shot["image"], shot["image_sha256"]
    elif problem == "stale":
        shot["image_sha256"] = "0" * 64
    else:
        (observation.parent / shot["image"]).unlink()
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    output = tmp_path / "review"
    row = build(compiled / "compile-receipt.json", observation, output)["shots"][0]
    assert row["decision"] == "review"
    assert "image" not in row
    (gap,) = [g for g in row["evidence_gaps"] if g["field"] == "image"]
    assert gap["status"] == ("stale" if problem == "stale" else "missing")
    page = (output / "index.html").read_text(encoding="utf-8")
    assert "Evidence to resolve" in page and "board image" in page


def test_fixture_opt_out_and_held_repairs(compiled, tmp_path, project):
    observation, evidence = project
    fixture = evidence["shots"]["frame-001"]
    fixture["mode"] = "fixture"
    del fixture["image"], fixture["image_sha256"]
    held = evidence["shots"]["frame-003"]
    held["board"].update(plan="plan.json", gate="gate.json")
    held["observed"]["crack remains visible"].update(status="ambiguous")
    (observation.parent / "plan.json").write_text('{"frames": []}', encoding="utf-8")
    (observation.parent / "gate.json").write_text(
        '{"opt_out": true, "message": "The editor waived the pixel check."}', encoding="utf-8"
    )
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    output = tmp_path / "review"
    rows = build(compiled / "compile-receipt.json", observation, output)["shots"]
    assert rows[0]["decision"] == "proceed"
    assert rows[2]["decision"] == "review" and rows[2]["repair_state"] == "held"
    assert rows[2]["issues"][0]["failed_samples"] == [2, 3.75]
    statuses = {gap["field"]: gap["status"] for gap in rows[2]["evidence_gaps"]}
    assert statuses == {"visible_locks": "ambiguous", "board": "opt_out"}
    page = (output / "index.html").read_text(encoding="utf-8")
    assert 'data-seek="2.0"' in page
    assert "Repair held" in page and "The editor waived the pixel check." in page


def test_lookalike_assets_and_malformed_gate_are_unverified(compiled, tmp_path, project):
    observation, evidence = project
    shot = evidence["shots"]["frame-001"]
    shot["take_mode"] = "local measurement"
    shot["board"].update(plan="plan.json", gate="gate.json")
    (observation.parent / "plan.json").write_text(
        '{"frames": [{"frame_id": "frame-001"}]}', encoding="utf-8"
    )
    (observation.parent / "gate.json").write_text('{"receipts": null}', encoding="utf-8")
    content = b"This is evidence of neither image nor take."
    for field, name in (("image", "fake.jpg"), ("media", "fake.mp4")):
        (observation.parent / name).write_bytes(content)
        shot.update({field: name, f"{field}_sha256": hashlib.sha256(content).hexdigest()})
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    output = tmp_path / "review"
    row = build(compiled / "compile-receipt.json", observation, output)["shots"][0]
    assert row["decision"] == "review"
    assert "image" not in row and "media" not in row
    assert {g["field"] for g in row["evidence_gaps"]} == {"image", "media", "board", "take_mode"}


@pytest.mark.parametrize("without_pillow", [False, True])
def test_truncated_jpeg_cannot_satisfy_visual_board(
    compiled, tmp_path, project, monkeypatch, without_pillow
):
    if without_pillow:
        monkeypatch.setitem(sys.modules, "PIL.Image", None)
    observation, evidence = project
    receipt = compiled / "compile-receipt.json"
    healthy = build(receipt, observation, tmp_path / "healthy")["shots"][0]
    assert healthy["decision"] == "proceed"
    assert (tmp_path / "healthy" / healthy["image"]).is_file()
    assert healthy["board"]["file_check"] == "known demo asset"

    shot = evidence["shots"]["frame-001"]
    truncated = b"\xff\xd8\xff"
    shot.setdefault("board", {})["file_check"] = "pixels decoded"
    path = observation.parent / shot["image"]
    path.write_bytes(truncated)
    shot["image_sha256"] = hashlib.sha256(truncated).hexdigest()
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    rejected = build(receipt, observation, tmp_path / "rejected")["shots"][0]
    assert rejected["decision"] == "review" and "image" not in rejected
    assert "file_check" not in rejected["board"]
    gap, = [item for item in rejected["evidence_gaps"] if item["field"] == "image"]
    assert gap["status"] == "unverified" and "PNG" in gap["action"]


def test_new_jpeg_with_no_decoder_has_actionable_gap(compiled, tmp_path, project, monkeypatch):
    monkeypatch.setitem(sys.modules, "PIL.Image", None)
    observation, evidence = project
    shot = evidence["shots"]["frame-001"]
    path = observation.parent / shot["image"]
    valid = path.read_bytes()
    # A JPEG comment changes the digest without changing the encoded pixels.
    changed = valid[:2] + b"\xff\xfe\x00\x06test" + valid[2:]
    path.write_bytes(changed)
    shot["image_sha256"] = hashlib.sha256(changed).hexdigest()
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    output = tmp_path / "review"
    row = build(compiled / "compile-receipt.json", observation, output)["shots"][0]
    assert row["decision"] == "review" and "file_check" not in row["board"]
    image, = [gap for gap in row["evidence_gaps"] if gap["field"] == "image"]
    assert image["status"] == "unverified" and "install Pillow" in image["action"]
    assert "install Pillow" in (output / "index.html").read_text(encoding="utf-8")


def test_editor_history_survives_move_and_marks_changed_evidence(compiled, tmp_path, project):
    observation, evidence = project

    def review(output, *arguments):
        cmd = [
            sys.executable,
            str(workflow.ROOT / "scripts/kubrick.py"),
            "do",
            "bundle",
            "--action",
            "review",
            "--receipt",
            str(compiled / "compile-receipt.json"),
            "--input",
            str(observation),
            "--out",
            output,
            *arguments,
        ]
        run = subprocess.run(cmd, cwd=tmp_path, capture_output=True, text=True)
        assert run.returncode == 0, run.stdout + run.stderr
        return json.loads((tmp_path / output / "review.json").read_text(encoding="utf-8"))

    first = review("first", "--decision", "frame-001", "proceed", "<img onerror=alert(1)>")
    (tmp_path / "first").rename(tmp_path / "moved bundle")
    same = review("same", "--previous-review", "moved bundle/review.json")
    assert same["editor_decisions"] == first["editor_decisions"]
    shot = evidence["shots"]["frame-001"]
    new_board = observation.parent / "board-2.jpg"
    new_digest = hashlib.sha256(new_board.read_bytes()).hexdigest()
    shot.update(image=new_board.name, image_sha256=new_digest)
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    revised = review(
        "revised",
        "--previous-review",
        "same/review.json",
        "--decision",
        "frame-001",
        "review",
        "Compare the staging.",
    )
    assert revised["spend_authority"] == "not_evaluated"
    assert revised["shots"][0]["decision"] == "proceed"
    old, new = revised["editor_decisions"]
    assert (old["status"], new["status"]) == ("stale", "current")
    assert old["binding"]["evidence_key"] == new["binding"]["evidence_key"]
    assert old["binding"]["image_sha256"] != new["binding"]["image_sha256"]
    assert old["binding"]["review_revision"] != new["binding"]["review_revision"]
    row = revised["shots"][0]
    assert row["board_comparison"]["prior_image"] == first["shots"][0]["image"]
    output = tmp_path / "revised"
    assert (output / row["board_comparison"]["prior_image"]).is_file()
    assert (output / row["image"]).is_file()
    page = (output / "index.html").read_text(encoding="utf-8")
    assert "Prior board" in page and "Revised board" in page
    assert "<img onerror=alert(1)>" not in page and "&lt;img onerror=alert(1)&gt;" in page


def test_runner_timing_survives_review(compiled, tmp_path, project, monkeypatch):
    from kubrick.qc.local_media import LocalRunner

    def measured(self, commands):
        return {"status": "fail", "defects": [
            {"defect_code": "start_frame_mae", "t_start": 0.25, "t_end": 0.5,
             "failed_samples": [0.375]}]}

    monkeypatch.setattr(LocalRunner, "__call__", measured)
    observation, evidence = project
    shot = evidence["shots"]["frame-003"]
    shot.update(rate="24", trim=8, duration_frames=80, take_mode="local measurement")
    shot["take"].pop("vlm")
    shot["take"]["ffmpeg"] = True
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    out = tmp_path / "timed-review"
    build(compiled / "compile-receipt.json", observation, out)
    report = json.loads((out / "review.json").read_text(encoding="utf-8"))
    issue, = report["shots"][2]["issues"]
    assert (issue["t_start"], issue["t_end"], issue["failed_samples"]) == (0.25, 0.5, [0.375])
    assert 'data-seek="0.25"' in (out / "index.html").read_text(encoding="utf-8")
    otio = pytest.importorskip("opentimelineio")
    editorial = tmp_path / "timed-edit"
    build(compiled / "compile-receipt.json", observation, editorial, otio=True)
    timeline = otio.adapters.read_from_file(str(editorial / "picture.otio"))
    marker, = timeline.tracks[0][2].markers
    assert marker.marked_range.start_time.value == 8
    assert marker.marked_range.duration.value == 4
    assert marker.metadata["kubrick"]["t_start"] == 0.25


def test_editor_import_links_and_prior_video(compiled, tmp_path, project):
    observation, evidence = project
    receipt = compiled / "compile-receipt.json"
    first = build(receipt, observation, tmp_path / "first")
    last = first["shots"][2]
    assert first["shots"][0]["continuity"]["recheck_if_changed"] == ["frame-002", "frame-003"]
    assert first["repair_queue"][0]["shot_id"] == "frame-002"
    assert first["repair_queue"][0]["state"] == "verify"
    assert first["repair_queue"][1]["options"] == ["mask_edit"]
    file = tmp_path / "editor.json"
    entry = {"shot_id": "frame-003", "review_revision": last["review_revision"],
             "action": "repair", "note": "Keep the timing. Mask the indicator."}
    file.write_text(json.dumps({"version": 1, "decisions": [entry]}))
    second = build(receipt, observation, tmp_path / "second", decision_file=file,
                   previous_review=tmp_path / "first/review.json")
    assert second["editor_decisions"][0]["status"] == "current"
    assert second["editor_decisions"][0]["authority"] == "PROPOSED"
    assert second["shots"][2]["take_comparison"]["prior_media"] == last["media"]
    html = (tmp_path / "second/index.html").read_text(encoding="utf-8")
    assert "Prior take" in html and "Current take" in html and "Download decisions" in html
    assert "video[data-current]" in html
    assert all(row["change"] == "unchanged" for row in second["shots"])
    evidence["shots"]["frame-001"]["check_version"] = "new-observation"
    observation.write_text(json.dumps(evidence), encoding="utf-8")
    with pytest.raises(ValueError, match="stale"):
        build(receipt, observation, tmp_path / "invalid", decision_file=file)
    assert not (tmp_path / "invalid").exists()
    third = build(receipt, observation, tmp_path / "third",
                  previous_review=tmp_path / "second/review.json")
    assert third["editor_decisions"][0]["status"] == "stale"
    assert third["shots"][2]["needs_recheck"] is True
    assert all(row["change"] == "changed" for row in third["shots"])
