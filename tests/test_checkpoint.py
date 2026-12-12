"""Fault injection for offline, proposal-only stage recovery."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

from kubrick.runtime import checkpoint as cp

ROOT = Path(__file__).resolve().parents[1]


@pytest.fixture
def stage(tmp_path, monkeypatch):
    source = tmp_path / "source"
    source.mkdir()
    (source / "input").write_text("one")
    out = tmp_path / "result"
    monkeypatch.setattr(cp, "_tool_identity", lambda: "tool-a")

    def run(producer, **options):
        return cp.checkpoint("review", source, out, {"input": source / "input"}, options, producer)

    return source, out, run


def complete(folder):
    folder.mkdir()
    (folder / "review.json").write_text('{"authority":"PROPOSED"}')
    (folder / "index.html").write_text("report")


def unexpected(folder):
    pytest.fail("unexpected second run")


@pytest.mark.parametrize("fault", ["before", "partial", "after", "record", "publish"])
def test_interruption_then_recovery(stage, monkeypatch, fault):
    _, out, run = stage

    def crash(*args):
        raise InterruptedError("interrupted")

    def produce(folder):
        if fault == "before":
            crash()
        if fault == "partial":
            folder.mkdir()
            (folder / "review.json").write_text("{")
            crash()
        complete(folder)
        if fault == "after":
            crash()

    with monkeypatch.context() as patch:
        if fault == "publish":
            patch.setattr(cp.os, "rename", crash)
        if fault == "record":
            patch.setattr(cp, "write_text_bounded", crash)
        with pytest.raises(InterruptedError):
            run(produce)
    assert not out.exists()
    assert not run(complete)
    assert run(unexpected)


def test_changed_invalid_or_unresolved_stage(stage, monkeypatch):
    source, out, run = stage
    assert not run(complete)
    with pytest.raises(ValueError, match="changed"):
        run(unexpected, strict=True)
    with monkeypatch.context() as patch:
        patch.setattr(cp, "_tool_identity", lambda: "tool-b")
        with pytest.raises(ValueError, match="changed"):
            run(unexpected)
    (source / "input").write_text("two")
    with pytest.raises(ValueError, match="changed"):
        run(unexpected)
    (source / "input").write_text("one")
    (out / "index.html").write_text("edited")
    with pytest.raises(ValueError, match="damaged"):
        run(unexpected)
    (out / cp.RECORD).write_text('{"attempt":"unknown","version":1}')
    with pytest.raises(ValueError, match="reconcile"):
        run(unexpected)
    (out / cp.RECORD).unlink()
    with pytest.raises(ValueError, match="uncommitted"):
        run(unexpected)
    assert (out / "index.html").read_text() == "edited"


def test_writer_exclusion_and_input_race(stage):
    source, out, run = stage

    def racing(folder):
        with pytest.raises(cp.LockBusy):
            run(unexpected)
        complete(folder)
        (source / "input").write_text("new")

    with pytest.raises(ValueError, match="changed"):
        run(racing)
    assert not out.exists()


def test_portable_compile_review_checkpoint(tmp_path):
    project = tmp_path / "production"
    source = project / "source"
    shutil.copytree(ROOT / "examples/authority-transfer-storyboard", source / "script")
    shutil.copytree(ROOT / "examples/local-review", source / "observations")
    compiler = [
        "compile",
        "--mode",
        "storyboard",
        "--provider",
        "grok-imagine",
        "--brief",
        "source/script/brief.yaml",
        "--ledger",
        "source/script/symbolic-ledger.yaml",
        "--storyboard-plan",
        "source/script/storyboard-plan.yaml",
        "--out",
        "compiled",
    ]
    review = [
        "bundle",
        "--action",
        "review",
        "--receipt",
        "compiled/compile-receipt.json",
        "--input",
        "source/observations/observations.json",
        "--out",
        "../review",
    ]

    # Block outbound Python connections in the CLI and its Python child processes.
    probe = tmp_path / "probe"
    probe.mkdir()
    (probe / "sitecustomize.py").write_text(
        "import sys, pathlib\n"
        "base = pathlib.Path(__file__).parent\n"
        "(base / 'loaded').touch()\n"
        "def audit(event, args):\n"
        "    if event in ('socket.connect', 'socket.getaddrinfo', 'socket.sendto'):\n"
        "        (base / 'network-attempt').touch()\n"
        "        raise RuntimeError('unexpected network operation')\n"
        "sys.addaudithook(audit)\n",
        encoding="utf-8",
    )
    env = dict(os.environ)
    env["PYTHONPATH"] = os.pathsep.join(filter(None, (str(probe), env.get("PYTHONPATH"))))

    def invoke(*args):
        result = subprocess.run(
            [sys.executable, str(ROOT / "scripts/kubrick.py"), "do", *args],
            cwd=project,
            env=env,
            text=True,
            capture_output=True,
            timeout=180,
        )
        assert result.returncode == 0, result.stdout + result.stderr

    invoke(*compiler, "--resume", "--root", "source")
    invoke(*review, "--resume", "--root", ".")
    receipt = project / "compiled/compile-receipt.json"
    report = tmp_path / "review/review.json"
    before = [path.read_bytes() for path in (receipt, report)]
    project = project.rename(tmp_path / "moved")
    invoke(*compiler, "--resume", "--root", "source")
    invoke(*review, "--resume", "--root", ".")
    assert before == [(project / "compiled/compile-receipt.json").read_bytes(), report.read_bytes()]
    invoke(*review[:-1], "../ordinary")
    assert json.loads(before[1]) == json.loads((tmp_path / "ordinary/review.json").read_bytes())
    assert json.loads(before[1])["authority"] == "PROPOSED"
    assert (probe / "loaded").exists()
    assert not (probe / "network-attempt").exists()
