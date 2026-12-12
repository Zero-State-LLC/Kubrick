#!/usr/bin/env python3
"""Verify issue #156 exceptions with Gitleaks and disposable Git history.

Run from a full development clone, not an installed skill. No provider calls.
Synthetic credential-shaped values and redacted reports stay in a temporary tree.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
COMMITS = (
    "2a13966b46d65c344152a7e8a3b570bd147b7405",
    "c24e992d70c30f6c2e0d7c35ada0b2f09246ce5f",
    "df12c0f208ba9ca876a86623dfe676cc01964e79",
)
PATHS = (
    "examples/local-review/observations.json",
    "skills/kubrick/examples/local-review/observations.json",
)
CAUSAL_FINDINGS = {
    "fd8f48ee8aed6a03d7b63505ddbd55792d526c4b:"
    "scripts/test_causal_chain_gate.py:generic-api-key:356",
    "fd8f48ee8aed6a03d7b63505ddbd55792d526c4b:"
    "skills/kubrick/scripts/test_causal_chain_gate.py:generic-api-key:356",
}


def require(condition: bool, message: str) -> None:
    if not condition:
        raise RuntimeError(message)


def git(repo: Path, *args: str) -> str:
    result = subprocess.run(
        ["git", "-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false",
         "-c", "user.name=Scanner regression", "-c", "user.email=scanner@example.invalid",
         *args],
        cwd=repo, capture_output=True, text=True, check=False,
    )
    require(result.returncode == 0, "disposable Git operation failed")
    return result.stdout.strip()


def scan(binary: str, repo: Path, ignore: Path, report: Path) -> tuple[int, list]:
    result = subprocess.run(
        [binary, "detect", "--source", str(repo), "--config", str(ROOT / ".gitleaks.toml"),
         "--gitleaks-ignore-path", str(ignore), "--redact", "--no-banner",
         "--report-format", "json", "--report-path", str(report)],
        cwd=repo, capture_output=True, text=True, check=False,
    )
    require(result.returncode in (0, 1) and report.is_file(), "Gitleaks execution failed")
    findings = json.loads(report.read_text(encoding="utf-8"))
    require(isinstance(findings, list), "invalid scanner report")
    require(result.returncode == (1 if findings else 0), "scanner exit/report mismatch")
    return result.returncode, findings


def commit(repo: Path, message: str) -> str:
    git(repo, "add", ".")
    git(repo, "commit", "-m", message)
    return git(repo, "rev-parse", "HEAD")


def validate(binary: str) -> None:
    version = subprocess.run([binary, "version"], capture_output=True, text=True, check=True)
    require(version.stdout.strip() == "8.30.1", "use Gitleaks 8.30.1, matching security CI")
    ignore = ROOT / ".gitleaksignore"
    entries = [line.strip() for line in ignore.read_text().splitlines()
               if line.strip() and not line.lstrip().startswith("#")]
    expected = {f"{sha}:{path}:generic-api-key:{line}"
                for sha in COMMITS for path in PATHS for line in (9, 54, 106)}
    expected |= CAUSAL_FINDINGS
    require(len(entries) == 20 and set(entries) == expected, "exception set differs from approval")

    with tempfile.TemporaryDirectory(prefix="kubrick-scanner-") as directory:
        scratch = Path(directory)
        empty = scratch / "empty-ignore"
        empty.write_text("")
        # Gitleaks also loads source/.gitleaksignore even with an explicit
        # ignore-path flag. A bare mirror preserves history without a working
        # tree ignore file, so the control scan cannot inherit our exceptions.
        history = scratch / "history.git"
        git(scratch, "clone", "--mirror", "--no-hardlinks", str(ROOT), str(history))
        _, original = scan(binary, history, empty, scratch / "original.json")
        require(len(original) == 20 and {f["Fingerprint"] for f in original} == expected,
                "unfiltered history differs from the 20 reviewed findings")
        code, filtered = scan(binary, ROOT, ignore, scratch / "filtered.json")
        require(code == 0 and not filtered, "full history still has unreviewed findings")
        print("PASS: exactly 20 reviewed historical findings; zero after exact exceptions")

        probe = scratch / "probe"
        probe.mkdir()
        git(probe, "init")
        for path in PATHS:
            target = probe / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, target)
        first = commit(probe, "reintroduce unchanged observations")
        code, findings = scan(binary, probe, ignore, scratch / "new-commit.json")
        wanted = {f"{first}:{path}:generic-api-key:{line}"
                  for path in PATHS for line in (9, 54, 106)}
        require(code == 1 and wanted <= {f["Fingerprint"] for f in findings},
                "same evidence in a new commit was incorrectly suppressed")
        print("PASS: all six unchanged evidence values in a new commit remain detected")

        target = probe / PATHS[0]
        data = json.loads(target.read_text())
        data["shots"]["frame-001"]["evidence_key"] = hashlib.sha256(b"changed evidence").hexdigest()
        target.write_text(json.dumps(data, indent=2) + "\n")
        changed = commit(probe, "change one evidence fingerprint")
        code, findings = scan(binary, probe, ignore, scratch / "changed.json")
        require(code == 1 and any(f["Commit"] == changed and f["File"] == PATHS[0]
                                 and f["RuleID"] == "generic-api-key" for f in findings),
                "changed evidence at the same path was incorrectly suppressed")
        print("PASS: a changed evidence value at the same path remains detected")

        # Nonfunctional generated values, never real credentials or printed output.
        generic = hashlib.sha256(b"synthetic generic credential regression").hexdigest()
        github = "ghp_" + hashlib.sha256(b"synthetic provider regression").hexdigest()[:36]
        (probe / "credential_probe.py").write_text(
            f'api_key = "{generic}"\ngithub_token = "{github}"\n'
        )
        credential = commit(probe, "add synthetic credential-shaped probes")
        code, findings = scan(binary, probe, ignore, scratch / "credentials.json")
        rules = {f["RuleID"] for f in findings if f["Commit"] == credential
                 and f["File"] == "credential_probe.py"}
        require(code == 1 and {"generic-api-key", "github-pat"} <= rules,
                "generic or provider-specific credential detection no longer fails closed")
        print("PASS: synthetic generic and GitHub credential probes still fail the scan")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gitleaks", default="gitleaks")
    args = parser.parse_args()
    binary = shutil.which(args.gitleaks)
    if not binary:
        parser.error("Gitleaks 8.30.1 is required; this check never silently skips")
    try:
        validate(binary)
    except (RuntimeError, OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"FAIL: {error}")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
