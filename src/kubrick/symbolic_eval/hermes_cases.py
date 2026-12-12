"""Fixtures exercised by check --action eval. No visual-model call."""

from __future__ import annotations

import json
from pathlib import Path

import yaml

from kubrick.symbolic_eval.pipeline import evaluate


def symbolic_interpretation_cases(root: Path) -> list[dict[str, object]]:
    folder = root / "evals" / "symbolic-interpretation"
    specs = (
        ("symbolic_eval_clear", "clear.yaml", "VERIFIED"),
        ("symbolic_eval_stage_skip", "stage-skip.yaml", "REJECTED"),
    )
    results: list[dict[str, object]] = []
    for name, filename, expected in specs:
        loaded = yaml.safe_load((folder / filename).read_text(encoding="utf-8"))
        report: dict[str, object]
        if isinstance(loaded, dict):
            report = evaluate(loaded)
            ok = (
                report.get("status") == expected
                and report.get("authority") == "PROPOSED"
                and report.get("vlm_calls") == 0
            )
        else:
            report = {}
            ok = False
        results.append(
            {
                "name": name,
                "status": "PASS" if ok else "FAIL",
                "returncode": 0 if ok else 1,
                "expected": 0,
                "stdout": json.dumps(
                    {
                        "status": report.get("status"),
                        "state": report.get("state"),
                        "vlm_calls": report.get("vlm_calls"),
                    }
                ),
                "stderr": "" if ok else "symbolic interpretation fixture diverged",
            }
        )
    return results
