"""Run the developer checks from any shell with the candidate's CI dependencies."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", choices=("fast", "full"))
    args = parser.parse_args()
    env = dict(os.environ, PYTHONUTF8="1", KUBRICK_COVERAGE_ROOT=str(ROOT))
    env["PATH"] = str(Path(sys.executable).parent) + os.pathsep + env.get("PATH", "")
    # Always exercise this checkout even when invoked from an installed film project.
    for name in ("KUBRICK_CALLER_CWD", "KUBRICK_PROJECT_DIR", "COVERAGE_PROCESS_START"):
        env.pop(name, None)

    def run(*command: str) -> int:
        print("+ python", *command, flush=True)
        return subprocess.run([sys.executable, *command], cwd=ROOT, env=env).returncode

    if args.profile == "fast":
        return run("scripts/kubrick.py", "do", "check", "--action", "smoke") or run(
            "-m", "pytest", "-q", "-ra", "scripts/test_intent_router.py",
            "scripts/test_caller_paths.py", "scripts/test_workflow_qc_regressions.py",
        )

    reports = ROOT / "out" / "verification"
    reports.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="run-", dir=reports))
    env["COVERAGE_FILE"] = str(folder / ".coverage")
    env["COVERAGE_RCFILE"] = str(ROOT / ".coveragerc")
    checks = [
        ("-m", "coverage", "run", "-m", "pytest", "-q", "-ra", "--tb=short",
         "scripts", "tests", "tests_audit"),
        ("-m", "coverage", "run", "scripts/run_hermes_evals.py"),
        ("-m", "coverage", "combine", str(folder)),
        ("-m", "coverage", "report", "--format=total", "--fail-under=75"),
        ("-m", "coverage", "json", "-o", str(folder / "coverage.json")),
        ("scripts/check_hub_sync.py",),
        ("scripts/check_workflows.py",),
        ("scripts/audit_release_version.py", "--strict"),
        ("scripts/check_doc_links.py",),
        ("scripts/check_no_new_em_dash.py", "--all"),
        ("scripts/check_lint_ratchet.py",),
    ]
    results = [{"command": command, "exit_code": run(*command)} for command in checks]
    (folder / "checks.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print("Verification reports:", folder)
    return int(any(row["exit_code"] for row in results))


if __name__ == "__main__":
    raise SystemExit(main())
