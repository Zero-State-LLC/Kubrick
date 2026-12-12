"""Validate private Kubrick pilot records offline. No automatic approval or upload."""

from __future__ import annotations

import argparse
import csv
import json
import math
import re
import sys
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))

from kubrick.qc.benchmark import VERSION, freeze, score  # noqa: E402
from kubrick.runtime.runtime_identity import file_digest  # noqa: E402

SHARED = ("media_ref", "lock", "expected_fact", "start_s", "end_s")
TASKS = ("located", "explained", "corrected", "reopened")
ORDERS = {"baseline-first", "candidate-first"}


def records(path, key="id"):
    result = {}
    with path.open(encoding="utf-8-sig", newline="") as stream:
        reader = csv.DictReader(stream)
        headers = reader.fieldnames or []
        if len(headers) != len(set(headers)):
            raise ValueError("duplicate columns")
        for index, row in enumerate(reader, 2):
            if None in row or any(not (v or "").strip() for v in row.values()):
                raise ValueError(f"{path.name} row {index} requires completed fields")
            item = {k: v.strip() for k, v in row.items()}
            identity = item[key].casefold()
            if identity in result:
                raise ValueError(f"duplicate {key} in {path.name}")
            result[identity] = item
    if not result:
        raise ValueError(f"no records in {path.name}")
    return result


def _seconds(raw):
    number = float(raw)
    if not math.isfinite(number) or number < 0:
        raise ValueError("invalid time")
    return number


def prepare(private, configuration):
    """Join by case ID and validate both blind sheets before freezing a new roster."""
    private = private.resolve()
    names = ("roster", "reviewer-a", "reviewer-b", "adjudication")
    roster, first, second, decisions = [records(private / f"{name}.csv") for name in names]
    if any(table.keys() != roster.keys() for table in (first, second, decisions)):
        raise ValueError("case IDs differ between sheets")
    if not isinstance(configuration, dict) or not configuration:
        raise ValueError("supply the frozen judge configuration")
    cases = []
    hashes, ownership, segments = {}, {}, set()
    for key, row in roster.items():
        a, b, decision = first[key], second[key], decisions[key]
        if row["rights_cleared"].lower() != "true" or (
            decision["independent_human_label"].lower() != "true"
        ):
            raise ValueError(f"{key} lacks clearance or independent labels")
        if a["reviewer"].casefold() == b["reviewer"].casefold():
            raise ValueError(f"{key} needs distinct reviewers")
        if any(item["id"] != row["id"] for item in (a, b, decision)):
            raise ValueError(f"{key} inconsistent case ID")
        start, end = _seconds(row["start_s"]), _seconds(row["end_s"])
        for tag, review in (("a", a), ("b", b)):
            if any(review[field] != row[field] for field in SHARED):
                raise ValueError(f"{key} altered blind case")
            if (
                decision[f"reviewer_{tag}"] != review["reviewer"]
                or decision[f"label_{tag}"] != review["label"]
                or review["label"] not in {"clean", "critical", "unresolved"}
            ):
                raise ValueError(f"{key} reviewer record mismatch")
            if not start <= _seconds(review["evidence_time_s"]) <= end:
                raise ValueError(f"{key} evidence outside the interval")
        if decision["final_label"] not in {"clean", "critical"}:
            raise ValueError(f"{key} unresolved adjudication")
        relative = Path(row["media_ref"])
        if relative.anchor or ".." in relative.parts:
            raise ValueError(f"{key} needs a relative media reference")
        path = (private / relative).resolve()
        if not path.is_relative_to(private) or not path.is_file():
            raise ValueError(f"{key} missing or external media")
        if path not in hashes:
            hashes[path] = file_digest(path)
        digest = hashes[path]
        if row["sha256"].lower() != digest:
            raise ValueError(f"{key} media digest mismatch")
        group = (row["project"].casefold(), row["split"])
        if ownership.setdefault(digest, group) != group:
            raise ValueError(f"{key} media reused across projects or splits")
        segment = (digest, row["lock"].casefold(), start, end)
        if segment in segments:
            raise ValueError(f"{key} duplicate evidence interval for the same lock")
        segments.add(segment)
        cases.append(
            {
                **{k: row[k] for k in ("id", "project", "source_take", "lock", "split", "rights")},
                "sha256": digest,
                "start_s": start,
                "end_s": end,
                "expected_fact": row["expected_fact"],
                "views": sorted(set(row["views"].replace(",", " ").lower().split())),
                "label": decision["final_label"],
                "adjudication": decision,
                "reviewer": [a["reviewer"], b["reviewer"]],
                "observations": [a, b],
                "rights_cleared": True,
                "independent_human_label": True,
            }
        )
    frozen = freeze(
        {
            "version": VERSION,
            "synthetic": False,
            "judge_configuration": configuration,
            "cases": cases,
        }
    )
    # Eligibility uses the same policy as the scorer, with no invented predictions.
    if not score(frozen, {"freeze_sha256": frozen["freeze_sha256"], "results": []})[
        "pilot_eligible"
    ]:
        raise ValueError("insufficient holdout projects, views or label counts")
    return frozen


def usability(path):
    """Summarize paired reviewer tasks independently of visual detection scores."""
    participants = list(records(path, "participant").values())
    orders = {r["order"] for r in participants}
    if len(participants) < 3 or orders != ORDERS:
        raise ValueError("need three distinct participants and both task orders")
    builds = {(r["baseline_sha"], r["candidate_sha"], r["task_set"]) for r in participants}
    if any(
        not re.fullmatch("[0-9a-f]{40}", r[k])
        for r in participants
        for k in ("baseline_sha", "candidate_sha")
    ):
        raise ValueError("identify the compared commits by full SHA")
    if len(builds) != 1 or participants[0]["baseline_sha"] == participants[0]["candidate_sha"]:
        raise ValueError("use one task set and a distinct baseline and candidate")
    if any(r["independent"].lower() != "true" for r in participants):
        raise ValueError("independent filmmaker attestation missing")
    times, misses = {}, {}
    for version in ("baseline", "candidate"):
        values = [_seconds(r[version + "_seconds"]) for r in participants]
        counts = [int(r[version + "_misses"]) for r in participants]
        if min(values) <= 0 or min(counts) < 0:
            raise ValueError("require positive elapsed time and nonnegative miss counts")
        times[version] = median(values)
        misses[version] = sum(counts)
    improvement = (times["baseline"] - times["candidate"]) / times["baseline"]
    complete = sum(
        all(r[k].lower() == "true" for k in (*TASKS, "unassisted")) for r in participants
    )
    passed = (
        complete == len(participants)
        and improvement >= 0.20
        and misses["candidate"] <= misses["baseline"]
    )
    return {
        "n": len(participants),
        "completed_unassisted": complete,
        "median_seconds": times,
        "misses": misses,
        "relative_improvement": improvement,
        "pilot_result": "pass" if passed else "fail",
        "authority": "PROPOSED",
        "baseline_sha": participants[0]["baseline_sha"],
        "candidate_sha": participants[0]["candidate_sha"],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("freeze", "usability"))
    parser.add_argument("private", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    try:
        if args.out.resolve().is_relative_to(ROOT):
            raise ValueError("keep pilot outputs outside the checkout")
        if args.mode == "freeze":
            config = json.loads((args.private / "judge.json").read_text(encoding="utf-8"))
            result = prepare(args.private, config)
        else:
            result = usability(args.private / "usability.csv")
        payload = json.dumps(result, indent=2, allow_nan=False)
        with args.out.open("x", encoding="utf-8") as stream:
            stream.write(payload + "\n")
    except (KeyError, TypeError, ValueError, OSError) as exc:
        parser.error(str(exc))
    return 1 if result.get("pilot_result") == "fail" else 0


if __name__ == "__main__":
    raise SystemExit(main())
