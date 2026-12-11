"""Reproductions for release-candidate QA defects."""

import json
import sys
from pathlib import Path

import pytest
from test_full_take_qc import _case

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))
sys.path.insert(0, str(ROOT / "tools/board_calibration"))

import hold_vision_eval  # noqa: E402

from kubrick.qc.take_qc import score_full  # noqa: E402

FIX = ROOT / "evals/fixtures/ep01/hold-vision"


@pytest.mark.parametrize(
    "selection,damage",
    [
        (["999"], None),
        (["01", "999"], None),
        ([], None),
        (["01"], "take"),
        (["01"], "frame"),
        (["01"], "label"),
        (["01"], "empty"),
    ],
)
def test_incomplete_replay(tmp_path, selection, damage):
    manifest = json.loads((ROOT / "evals/calibration/board-image-ep01/manifest.json").read_text())
    items = manifest["items"]
    if damage == "take":
        items[:] = [item for item in items if not item["id"].startswith("frames:v01-t1")]
    if damage in {"label", "frame"}:
        frame = next(i for i in items if i["id"] == "frames:v01-t1-mid.png")
        if damage == "label":
            del frame["truth"]["head_dome"]
        else:
            items.remove(frame)
    if damage == "empty":
        items.clear()
    src, out = tmp_path / "manifest.json", tmp_path / "report.json"
    src.write_text(json.dumps(manifest))
    code = hold_vision_eval.main(
        [
            "--manifest",
            str(src),
            "--out",
            str(out),
            "--answers",
            str(FIX / "recorded-qwen3.5-flash.json"),
            "--route",
            f"detail=answers:{FIX / 'recorded-gemini-2.5-flash.json'}",
            "--shots",
            *selection,
        ]
    )
    assert code != 0
    assert json.loads(out.read_text())["completeness"]["errors"]


@pytest.mark.parametrize(
    "result",
    [
        {},
        None,
        {"status": "unexpected"},
        {"status": "pass", "defects": [{"defect_code": "mae"}]},
        {"status": "PROPOSED", "defects": [{}]},
        {"status": "PROPOSED", "defects": "bad"},
    ],
)
def test_runner_requires_completion(result):
    report = score_full(dict(_case("v09-t2"), ffmpeg=True), runner=lambda _: result)
    assert report["status"] == "NOT_COMPUTABLE"
    assert report["ffmpeg"]["state"] == "failed"
    assert report["ffmpeg"]["executed"] is False


@pytest.mark.parametrize("field", ["similarity", "threshold"])
@pytest.mark.parametrize("value", [float("nan"), float("inf"), -float("inf"), 1.01])
def test_invalid_identity(field, value):
    identity = {"similarity": 0.95, "threshold": 0.85, field: value}
    assert score_full(dict(_case("v09-t2"), identity=identity))["status"] == "NOT_COMPUTABLE"


def test_hold_timing_survives_full_check():
    from test_hold_vision import FRAMES, HOLDS, Table, judge_holds

    judged = judge_holds(HOLDS[:1], FRAMES, Table({(k, "Silicon hands?"): "no" for k in "ab"}))
    (defect,) = score_full(dict(_case("v09-t2"), vlm=judged["vlm"]))["defects"]
    assert (defect["t_start"], defect["t_end"], defect["failed_samples"]) == (2, 4, [2, 4])


def test_untimed_fixture_is_visible():
    fail = {"status": "fail", "defects": [{"defect_code": "light_emitter"}]}
    (defect,) = score_full(dict(_case("v09-t2"), vlm=fail))["defects"]
    assert defect["t_start"] is None and defect["t_end"] is None


def test_transient_and_missing_evidence_preserve_measured_samples():
    from test_hold_vision import FRAMES, HOLDS, Table, judge_holds

    from kubrick.qc.edit_route import route

    mixed = judge_holds(
        HOLDS, FRAMES, Table({("a", "Silicon hands?"): "no", ("b", "Silicon hands?"): "yes"})
    )
    assert mixed["holds"][0]["verdict"] == "borderline"
    assert mixed["holds"][0]["failed_samples"] == [2.0]
    assert mixed["vlm"]["status"] == "not_computable"
    observed = judge_holds(HOLDS, FRAMES, Table({(k, "Silicon hands?"): "no" for k in "ab"}))
    report = score_full(dict(_case("v09-t2"), vlm=observed["vlm"]))
    assert report["status"] == "NOT_COMPUTABLE"
    (proposal,) = route(report)["routes"]
    assert (proposal["t_start"], proposal["t_end"], proposal["failed_samples"]) == (2, 4, [2, 4])


def test_conflicting_interval_and_measured_zero():
    item = {"hold_id": "lamp", "defect_code": "VLM_HOLD_FAIL", "t_start": 0, "t_end": 0}

    def scored():
        return score_full(dict(_case("v09-t2"), vlm={"status": "fail", "defects": [item]}))

    assert scored()["defects"][0]["t_start"] is None
    item["failed_samples"] = [0.0]
    assert scored()["defects"][0]["t_start"] == 0.0
    item["failed_samples"] = [2.0]
    assert scored()["status"] == "NOT_COMPUTABLE"
