"""Install a project profile and build a portable, offline three-shot review."""

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--project", type=Path, required=True)
    parser.add_argument("--host", default="codex")
    parser.add_argument("--otio", action="store_true")
    args = parser.parse_args()
    project = args.project.resolve()
    project.mkdir(parents=True, exist_ok=True)
    started = time.perf_counter()
    installer = [sys.executable, str(ROOT / "scripts/install_host.py")]
    scope = ["--project", str(project), "--host", args.host]
    subprocess.run([*installer, "install", *scope], check=True)
    info = json.loads(subprocess.check_output([*installer, "doctor", *scope], encoding="utf-8"))
    payload = Path(info["payload"])
    cli = [info["interpreter"]["executable"], "-B", str(payload / "scripts/kubrick.py"),
           "--project", str(project), "do"]
    # Give every run its own inputs, prior receipts and review. Existing work stays intact.
    scene = Path(tempfile.mkdtemp(prefix="scene-", dir=project))
    story = scene / "authority-transfer-storyboard"
    observations = scene / "local-review"
    for target in (story, observations):
        shutil.copytree(payload / "examples" / target.name, target)
    compiled = scene / "compiled"
    review = scene / "review"
    compile_start = time.perf_counter()
    subprocess.run([*cli, "compile", "--mode", "storyboard", "--provider", "grok-imagine",
                    "--brief", story / "brief.yaml", "--ledger", story / "symbolic-ledger.yaml",
                    "--storyboard-plan", story / "storyboard-plan.yaml", "--out", compiled],
                   cwd=project, check=True)
    subprocess.run([*cli, "bundle", "--action", "review", "--receipt",
                    compiled / "compile-receipt.json",
                    "--input", observations / "observations.json",
                    "--out", review, *(["--otio"] if args.otio else [])],
                   cwd=project, check=True)
    elapsed = time.perf_counter()
    print(json.dumps({"review": str(review / "index.html"), "project": str(project),
                      "install_and_review_seconds": round(elapsed - started, 3),
                      "compile_and_review_seconds": round(elapsed - compile_start, 3)}, indent=2))


if __name__ == "__main__":
    main()
