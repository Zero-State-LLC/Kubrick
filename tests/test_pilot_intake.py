"""Private pilot intake mechanics only. These fixtures never qualify a production."""

import csv
import hashlib
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from tools.qualify_pilot import prepare, usability  # noqa: E402


def write_sheet(root, name, rows):
    template = ROOT / "docs/pilot" / name
    fields = template.read_text(encoding="utf-8").splitlines()[0].split(",")
    with (root / name).open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=fields, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(rows)


def test_empty_pilot_never_qualifies():
    with pytest.raises(ValueError, match="completed fields"):
        prepare(ROOT / "docs/pilot", {"version": "fixture"})
    with pytest.raises(ValueError, match="no records"):
        usability(ROOT / "docs/pilot/usability.csv")


def test_intake_checks_blind_records_and_bytes(tmp_path):
    rows = []
    for n in range(80):
        media = f"sample-{n}.bin"
        (tmp_path / media).write_bytes(bytes([n]))
        label = "clean" if n < 50 else "critical"
        rows.append(
            dict(
                id=f"case-{n}",
                project=f"test-{n % 2}",
                source_take=f"take-{n}",
                media_ref=media,
                sha256=hashlib.sha256(bytes([n])).hexdigest(),
                lock="badge",
                expected_fact="badge left",
                start_s=0,
                end_s=2,
                views="visible wide pov chain cut occluded",
                split="holdout",
                rights="test fixture only",
                rights_cleared=True,
                label=label,
                observed_fact="example",
                evidence_time_s=1,
                reviewer_a="fixture A",
                reviewer_b="fixture B",
                label_a=label,
                label_b=label,
                adjudicator="fixture C",
                final_label=label,
                adjudication="agreement",
                independent_human_label=True,
            )
        )
    write_sheet(tmp_path, "roster.csv", rows)
    for name in ("a", "b"):
        write_sheet(
            tmp_path,
            f"reviewer-{name}.csv",
            [dict(r, reviewer=r[f"reviewer_{name}"]) for r in rows],
        )
    write_sheet(tmp_path, "adjudication.csv", rows)
    config = {"version": "unit-test"}
    assert len(prepare(tmp_path, config)["manifest"]["cases"]) == 80
    (tmp_path / "sample-0.bin").write_bytes(b"changed")
    with pytest.raises(ValueError, match="digest mismatch"):
        prepare(tmp_path, config)
    rows[0]["rights_cleared"] = False
    write_sheet(tmp_path, "roster.csv", rows)
    with pytest.raises(ValueError, match="clearance"):
        prepare(tmp_path, config)


def test_usability_requires_independence_and_quality(tmp_path):
    path = tmp_path / "usability.csv"
    rows = [
        dict(
            participant=str(n),
            independent=True,
            order="baseline-first" if n % 2 else "candidate-first",
            baseline_sha="a" * 40,
            candidate_sha="b" * 40,
            task_set="example",
            baseline_seconds=100,
            candidate_seconds=80,
            baseline_misses=0,
            candidate_misses=0,
            located=True,
            explained=True,
            corrected=True,
            reopened=True,
            unassisted=True,
        )
        for n in range(3)
    ]
    write_sheet(tmp_path, path.name, rows)
    assert usability(path)["pilot_result"] == "pass"
    rows[1]["candidate_misses"] = 1
    write_sheet(tmp_path, path.name, rows)
    assert usability(path)["pilot_result"] == "fail"
    rows[1]["independent"] = False
    write_sheet(tmp_path, path.name, rows)
    with pytest.raises(ValueError, match="independent"):
        usability(path)
