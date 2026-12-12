"""Freeze project-grouped independent labels and score a separate prediction file."""

from __future__ import annotations

import argparse
import hashlib
import json
import math
from collections import Counter, defaultdict
from pathlib import Path

PILOT = {
    "minimum_clean": 50,
    "minimum_critical": 30,
    "minimum_projects": 2,
    "maximum_clean_block_rate": 0.10,
    "minimum_critical_detection_rate": 0.90,
}
VERSION = "kubrick-holdout/1"
MODES = {"pass", "detected", "warn", "unverified"}
VIEWS = {"visible", "occluded", "wide", "pov", "cut", "chain"}


def digest(value):
    return hashlib.sha256(
        json.dumps(value, sort_keys=True, allow_nan=False, separators=(",", ":")).encode()
    ).hexdigest()


def freeze(manifest):
    if manifest.get("version") != VERSION or not manifest.get("judge_configuration"):
        raise ValueError("missing benchmark version or judge configuration")
    cases = manifest.get("cases")
    if not isinstance(cases, list) or not cases:
        raise ValueError("no cases")
    if not isinstance(manifest.get("synthetic"), bool):
        raise ValueError("declare whether the benchmark is synthetic")
    ids: set[str] = set()
    projects: dict[str, str] = {}
    takes: dict[str, str] = {}
    for c in cases:
        for k in (
            "id",
            "project",
            "source_take",
            "lock",
            "label",
            "split",
            "reviewer",
            "rights",
            "views",
            "adjudication",
        ):
            if not c.get(k):
                raise ValueError(f"case missing {k}")
        if c["id"] in ids or c["split"] not in {"tuning", "holdout"}:
            raise ValueError("duplicate case or invalid split")
        if not manifest["synthetic"] and (
            c.get("independent_human_label") is not True or c.get("rights_cleared") is not True
        ):
            raise ValueError("owner holdout requires rights clearance and independent human labels")
        ids.add(c["id"])
        if c["label"] not in {"clean", "critical"} or not set(c["views"]) <= VIEWS:
            raise ValueError("unknown label or viewing condition")
        if projects.setdefault(c["project"], c["split"]) != c["split"]:
            raise ValueError("project crosses split")
        if takes.setdefault(c["source_take"], c["split"]) != c["split"]:
            raise ValueError("source take crosses split")
    payload = {"manifest": manifest, "pilot": PILOT, "metric_version": VERSION}
    return {**payload, "freeze_sha256": digest(payload)}


def interval(n, d):
    """Wilson 95% interval. Case-level only; closely related frames are clustered."""
    if not d:
        return None
    p, z = n / d, 1.95996398454
    den = 1 + z * z / d
    center = (p + z * z / (2 * d)) / den
    spread = z * math.sqrt(p * (1 - p) / d + z * z / (4 * d * d)) / den
    return [max(0.0, center - spread), min(1.0, center + spread)]


def summary(pairs):
    counts: Counter[str] = Counter()
    for case, prediction in pairs:
        state = prediction["status"]
        critical = case["label"] == "critical"
        hit = state == "detected" and prediction.get("lock") == case["lock"]
        blocked = prediction["blocks"]
        counts["critical" if critical else "clean"] += 1
        counts["confirmed"] += int(critical and hit)
        counts["missed"] += int(critical and not hit)
        counts["clean_blocks"] += int(not critical and blocked)
        counts["warnings"] += int(state == "warn")
        counts["unverified"] += int(state == "unverified")
        counts["blocked_abstentions"] += int(state == "unverified" and blocked)
    for key in (
        "clean",
        "critical",
        "confirmed",
        "missed",
        "clean_blocks",
        "warnings",
        "unverified",
        "blocked_abstentions",
    ):
        counts.setdefault(key, 0)
    return {
        **counts,
        "cases": len(pairs),
        "computed": len(pairs) - counts["unverified"],
        "clean_block_95": interval(counts["clean_blocks"], counts["clean"]),
        "critical_detection_95": interval(counts["confirmed"], counts["critical"]),
    }


def score(frozen, predictions):
    manifest = frozen["manifest"]
    if freeze(manifest) != frozen or predictions.get("freeze_sha256") != frozen["freeze_sha256"]:
        raise ValueError("freeze digest or policy mismatch")
    cases = [c for c in manifest["cases"] if c["split"] == "holdout"]
    known = {c["id"] for c in cases}
    answers = {}
    for p in predictions["results"]:
        if p["id"] not in known or p["id"] in answers or p["status"] not in MODES:
            raise ValueError("invalid prediction or case id")
        if not isinstance(p.get("blocks"), bool) or p["status"] == "detected" and not p.get("lock"):
            raise ValueError("prediction needs a spend decision and detected lock")
        if p["status"] == "pass" and p["blocks"]:
            raise ValueError("contradictory passing prediction")
        if p["status"] == "unverified" and not p["blocks"]:
            raise ValueError("unverified prediction must block")
        answers[p["id"]] = p
    pairs = [(c, answers.get(c["id"], {"status": "unverified", "blocks": True})) for c in cases]
    overall = summary(pairs)
    groups = {}
    for key in ("project", "lock", "view"):
        buckets = defaultdict(list)
        for c, p in pairs:
            for label in set(c["views"]) if key == "view" else [c[key]]:
                buckets[label].append((c, p))
        groups[key] = {k: summary(v) for k, v in sorted(buckets.items())}
        if key == "lock":
            for label, stats in groups[key].items():
                sufficient = (not manifest["synthetic"] and stats["clean"] >= PILOT["minimum_clean"]
                              and stats["critical"] >= PILOT["minimum_critical"]
                              and len({c["project"] for c, _ in buckets[label]})
                              >= PILOT["minimum_projects"])
                stats["sample_support"] = "pilot-sized" if sufficient else "unvalidated"
    clean, critical = overall.get("clean", 0), overall.get("critical", 0)
    eligible = (
        not manifest.get("synthetic", False)
        and clean >= PILOT["minimum_clean"]
        and critical >= PILOT["minimum_critical"]
        and len(groups["project"]) >= PILOT["minimum_projects"]
        and VIEWS <= {v for c in cases for v in c["views"]}
    )
    passed = (
        eligible
        and overall["clean_blocks"] / clean <= PILOT["maximum_clean_block_rate"]
        and overall["confirmed"] / critical >= PILOT["minimum_critical_detection_rate"]
    )
    # Resample whole projects. With two projects the range is descriptive only.
    import random

    rng = random.Random(2715)
    project_stats = list(groups["project"].values())
    draws: dict[str, list[float]] = {"clean_block_rate": [], "critical_detection_rate": []}
    for _ in range(1000):
        picked = rng.choices(project_stats, k=len(project_stats))
        for metric, n, d in (
            ("clean_block_rate", "clean_blocks", "clean"),
            ("critical_detection_rate", "confirmed", "critical"),
        ):
            total = sum(p[d] for p in picked)
            if total:
                draws[metric].append(sum(p[n] for p in picked) / total)
    cluster = {
        k: [sorted(v)[int(q * (len(v) - 1))] for q in (0.025, 0.975)] if v else None
        for k, v in draws.items()
    }
    return {
        "project_cluster_interval": cluster,
        "freeze_sha256": frozen["freeze_sha256"],
        "overall": overall,
        "by": groups,
        "missing_predictions": sorted(known - answers.keys()),
        "pilot_eligible": eligible,
        "pilot_result": ("pass" if passed else "fail") if eligible else "unvalidated",
        "uncertainty": "Wilson intervals treat cases as independent. See project-level counts; "
        "frames within a take or project can be correlated. Small slices remain unvalidated.",
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=["freeze", "score"])
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--predictions", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    a = parser.parse_args(argv)
    data = json.loads(a.input.read_text(encoding="utf-8"))
    if a.operation == "freeze":
        result = freeze(data)
        mode = "x"
    else:
        if not a.predictions:
            parser.error("score needs --predictions")
        result = score(data, json.loads(a.predictions.read_text(encoding="utf-8")))
        mode = "w"
    with a.out.open(mode, encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
