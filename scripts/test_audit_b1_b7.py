#!/usr/bin/env python3
"""Regression tests for audit bugs B1–B7 (#48–#54)."""
from __future__ import annotations

import io
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS = ROOT / "scripts"
sys.path.insert(0, str(SCRIPTS))
sys.path.insert(0, str(ROOT / "src"))

PY = sys.executable


def test_b1_sequence_adapt_every_shot() -> None:
    from surface_compilers import _parse_video_adapt_input, video_adapt

    multi = {
        "result": {
            "shots": [
                {"shot_id": "shot-a", "prompt": "one", "duration_seconds": 4},
                {"shot_id": "shot-b", "prompt": "two", "duration_seconds": 4},
                {"prompt": "three", "duration_seconds": 4},
            ]
        }
    }
    meta = video_adapt(json.dumps(multi), "demo", "generic")
    assert meta["status"] != "NOT_COMPUTABLE"
    combined, _seconds = _parse_video_adapt_input(json.dumps(multi))
    got = combined.get("frames")
    assert isinstance(got, list) and len(got) == 3
    ids = [frame.get("frame_id") for frame in got]
    assert ids[0] == "shot-a" and ids[1] == "shot-b"
    assert isinstance(ids[2], str) and ids[2] not in ("shot-a", "shot-b")
    bad = {"result": {"shots": [multi["result"]["shots"][0], "bad"]}}
    meta = video_adapt(json.dumps(bad), "demo", "generic")
    assert meta["status"] == "NOT_COMPUTABLE"
    diagnostic = meta.get("diagnostic")
    assert isinstance(diagnostic, dict)
    assert "index-1" in str(diagnostic.get("message"))
    single = {"result": {"shots": [multi["result"]["shots"][0]]}}
    packet, _duration = _parse_video_adapt_input(json.dumps(single))
    assert isinstance(packet, dict)
    frames = packet.get("frames")
    assert isinstance(frames, list) and frames


def test_b2_ci_runs_pytest_and_every_script_test() -> None:
    ci = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
    hermes = (ROOT / ".github/workflows/hermes-evals.yml").read_text(encoding="utf-8")
    assert "requirements-ci.txt" in ci
    assert ci.count("python tools/verify.py full") == 1
    # Observe the verifier's real argument vectors and failure propagation.
    import runpy
    from unittest.mock import patch

    verifier = runpy.run_path(str(ROOT / "tools/verify.py"))
    commands = []

    def simulate(argv, **kwargs):
        commands.append(argv)
        return subprocess.CompletedProcess(argv, 1 if "pytest" in argv else 0)

    with tempfile.TemporaryDirectory() as tmp, patch.dict(
        verifier["main"].__globals__, ROOT=Path(tmp)
    ), patch.object(sys, "argv", ["verify.py", "full"]), patch.object(
        subprocess, "run", side_effect=simulate
    ):
        assert verifier["main"]() != 0
    pytest_calls = [command for command in commands if "pytest" in command]
    assert len(pytest_calls) == 1
    assert pytest_calls[0][-3:] == ["scripts", "tests", "tests_audit"]
    assert "coverage" in pytest_calls[0]
    assert any("--fail-under=75" in command for command in commands)
    assert "for test in scripts/test_*.py" not in ci
    assert "stdlib-contract" in hermes and "validation-eval" in hermes
    eval_at = hermes.find("run_hermes_evals.py")
    assert eval_at > 0
    assert "check_hub_sync.py" in hermes[:eval_at]
    assert "check_hub_sync.py" in hermes[eval_at:]
    names = sorted(path.name for path in SCRIPTS.glob("test_*.py"))
    assert names
    project = (ROOT / "pyproject.toml").read_text(encoding="utf-8")
    assert 'testpaths = ["scripts", "tests", "tests_audit"]' in project
    assert 'python_files = ["test_*.py"]' in project


def test_b3_evolve_from_use_is_not_shipped() -> None:
    import intent_router as ir

    assert not (SCRIPTS / "evolve_from_use.py").exists()
    assert not (ROOT / "skills/kubrick/scripts/evolve_from_use.py").exists()
    required = (SCRIPTS / "validate_hermes_skill.py").read_text(encoding="utf-8")
    manifest = (ROOT / "kubrick.manifest.yaml").read_text(encoding="utf-8")
    skill = (ROOT / "SKILL.md").read_text(encoding="utf-8")
    assert "evolve_from_use.py" not in required
    assert "evolve_from_use.py" not in manifest
    assert "evolve_from_use.py" not in skill
    call = ir.resolve(["do", "learn", "--action", "evolve"])
    assert call.script.name == "propose_pattern_evolution.py"


def test_b4_corpus_coverage_writes_under_out() -> None:
    import audit_corpus_coverage as audit

    assert audit.REPORT == ROOT / "out" / "kubrick" / "corpus-coverage.json"
    assert "references/reports/" in (ROOT / ".gitignore").read_text(encoding="utf-8")
    forbidden = ROOT / "references" / "reports" / "corpus-coverage.json"
    with tempfile.TemporaryDirectory() as directory:
        destination = Path(directory) / "coverage.json"
        stdout = sys.stdout
        sys.stdout = io.StringIO()
        try:
            code = audit.main(["--output", str(destination)])
        finally:
            sys.stdout = stdout
        assert destination.is_file()
        assert code in {0, 1}
    assert not forbidden.exists()


def test_b5_design_build_routes_to_generate_design_spec() -> None:
    import intent_router as ir
    from surface_compilers import render_design_md
    from version_surfaces import product_version

    from kubrick.cli import _execution_argv

    call = ir.resolve(
        ["design-build", "--input", "templates/design-specification.yaml", "--output", "design.md"]
    )
    assert call.script.name == "generate_design_spec.py"
    argv = _execution_argv(call)
    assert argv == [
        "--input",
        "templates/design-specification.yaml",
        "--output",
        "design.md",
    ]
    build = ir.resolve(["do", "design", "--action", "build"])
    assert build.script.name == "design_surface.py"
    version = product_version(ROOT)
    rendered = render_design_md(
        {"creative-objective": "keep the door"},
        project_id="demo",
        revision="r1",
    )
    assert f"Generated by Kubrick v{version}" in rendered
    assert "Generated by Kubrick v0.16" not in rendered
    with tempfile.TemporaryDirectory() as directory:
        output = Path(directory) / "design.md"
        proc = subprocess.run(
            [
                PY, str(SCRIPTS / "kubrick.py"), "design-build",
                "--input", str(ROOT / "templates/design-specification.yaml"),
                "--output", str(output),
            ],
            cwd=ROOT, text=True, capture_output=True, check=False,
        )
        assert proc.returncode == 0, proc.stderr
        assert "## Design Pillars" in output.read_text(encoding="utf-8")


def _shadow(module: str, directory: Path) -> dict[str, str]:
    shadow = directory / f"{module}.py"
    shadow.write_text("raise ImportError('simulated missing module')\n", encoding="utf-8")
    env = os.environ.copy()
    previous = env.get("PYTHONPATH", "")
    env["PYTHONPATH"] = str(directory) + (os.pathsep + previous if previous else "")
    env["KUBRICK_DIAGNOSTICS"] = "json"
    return env


def _routed(module: str, args: list[str]) -> subprocess.CompletedProcess[str]:
    with tempfile.TemporaryDirectory() as directory:
        env = _shadow(module, Path(directory))
        return subprocess.run(
            [PY, str(SCRIPTS / "kubrick.py"), *args],
            cwd=ROOT, text=True, capture_output=True, check=False, env=env,
        )


def _diagnostic(proc: subprocess.CompletedProcess[str]) -> dict[str, object]:
    text = (proc.stderr or proc.stdout).strip().splitlines()[-1]
    loaded = json.loads(text)
    assert isinstance(loaded, dict)
    return loaded


def test_b7_missing_runtime_dependency_is_exit_4() -> None:
    plan = "examples/myslef-minder/storyboard-plan.yaml"
    retime = _routed(
        "yaml",
        ["video", "--action", "retime", "--provider", "keyframe", "--input", plan],
    )
    impact = _routed(
        "yaml",
        [
            "storyboard", "--action", "impact",
            "--storyboard", plan,
            "--takes", "examples/myslef-minder/takes.yaml",
            "--retake", "04",
        ],
    )
    adapt = _routed(
        "jsonschema",
        [
            "video",
            "--action",
            "adapt",
            "--provider",
            "keyframe",
            "--input",
            plan,
            "--output",
            "/tmp/p1-b7-adapt.yaml",
        ],
    )
    for proc, package in ((retime, "PyYAML"), (impact, "PyYAML"), (adapt, "jsonschema")):
        assert proc.returncode == 4, proc.stderr
        payload = _diagnostic(proc)
        assert payload["code"] == "DEPENDENCY_MISSING"
        assert payload["status"] == "DEPENDENCY_UNAVAILABLE"
        assert payload["exit_code"] == 4
        context = payload["context"]
        assert isinstance(context, dict)
        assert context["package"] == package
        assert "requirements.txt" in str(context["install"])


def main() -> None:
    test_b1_sequence_adapt_every_shot()
    test_b2_ci_runs_pytest_and_every_script_test()
    test_b3_evolve_from_use_is_not_shipped()
    test_b4_corpus_coverage_writes_under_out()
    test_b5_design_build_routes_to_generate_design_spec()
    test_b7_missing_runtime_dependency_is_exit_4()
    print("audit B1-B7 tests: PASS")


if __name__ == "__main__":
    main()
