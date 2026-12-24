"""Exercise the portable installer and explicit project runtime entry points."""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import install_host  # noqa: F401 - load the production package as the wrapper does

from kubrick.runtime import host_install
from kubrick.runtime.host_profiles import HOST_PROFILES

ROOT = Path(__file__).resolve().parents[1]
INSTALLER = ROOT / "scripts" / "install_host.py"


def _install(project: Path, *argv: str, status: int = 0) -> dict:
    result = subprocess.run(
        [sys.executable, str(INSTALLER), *argv, "--project", str(project)],
        cwd=project.parent,
        text=True,
        capture_output=True,
        timeout=120,
    )
    assert result.returncode == status, result.stderr
    return json.loads(result.stdout) if status == 0 else {"error": result.stderr}


def _send_mcp(command: list[str], cwd: Path, *calls: dict) -> list[dict]:
    messages = [{"jsonrpc": "2.0", "id": 1, "method": "tools/list"}]
    messages.extend({
        "jsonrpc": "2.0", "id": index, "method": "tools/call",
        "params": {"name": "kubrick_do", "arguments": arguments},
    } for index, arguments in enumerate(calls, start=2))
    result = subprocess.run(
        command,
        cwd=cwd,
        input="".join(json.dumps(message) + "\n" for message in messages),
        text=True, capture_output=True, timeout=30,
    )
    assert result.returncode == 0, result.stderr
    assert result.stderr == ""
    return [json.loads(line) for line in result.stdout.splitlines()]


def test_profiles_render_one_supported_discovery_file(tmp_path: Path) -> None:
    assert len({profile.path for profile in HOST_PROFILES.values()}) == len(HOST_PROFILES)
    for host, profile in HOST_PROFILES.items():
        text = profile.render(tmp_path, tmp_path / "payload", Path(sys.executable))
        assert "mcp_kubrick_server.py" in text
        assert "--project" in text
        if host == "aider":
            assert "--read" in text and not text.startswith("---\n")
        else:
            assert text.startswith("---\nname: kubrick\n")


def test_lifecycle_switch_rollback_and_preserve_neighbors(tmp_path: Path) -> None:
    project = tmp_path / "Studio project with spaces"
    project.mkdir()
    preview = _install(project, "preview", "--host", "codex")
    assert preview["operation"] == "install"
    assert not list(project.iterdir())

    other = project / ".claude" / "settings.json"
    other.parent.mkdir()
    unrelated = b'{"permissions":{"allow":["Read"]}}\n'
    other.write_bytes(unrelated)

    first = _install(project, "install", "--host", "codex")
    codex = Path(first["profile"])
    assert codex.is_file()
    assert (Path(first["payload"]) / "examples/local-review/colors.mp4").is_file()
    assert _install(project, "update")["payload"] == first["payload"]

    second = _install(project, "update", "--host", "claude")
    claude = Path(second["profile"])
    assert claude.is_file()
    assert not codex.exists()
    assert other.read_bytes() == unrelated

    rolled = _install(project, "rollback")
    assert rolled["payload"] == first["payload"]
    assert codex.is_file() and not claude.exists()
    assert not Path(second["payload"]).exists()
    _install(project, "uninstall")
    assert not codex.exists()
    assert not Path(first["payload"]).exists()
    assert other.read_bytes() == unrelated


def test_uninstall_retains_local_and_legacy_revision_files(tmp_path: Path) -> None:
    """Keep the retired generation in place when complete ownership cannot be verified."""
    initial = _install(tmp_path, "install", "--host", "codex")
    custom_file = Path(initial["payload"]) / "editor-notes.custom"
    custom_file.write_bytes(b"local notes")
    updated = _install(tmp_path, "update", "--host", "claude")
    active = tmp_path / ".kubrick/host-install/active.json"
    legacy = json.loads(active.read_text(encoding="utf-8"))
    legacy.pop("inventory_sha256")
    active.write_text(json.dumps(legacy), encoding="utf-8")
    _install(tmp_path, "uninstall")
    assert custom_file.read_bytes() == b"local notes"
    assert Path(updated["payload"]).is_dir()
    assert not Path(updated["profile"]).exists()
    assert not active.exists()


def test_unmanaged_and_edited_files_are_preserved(tmp_path: Path) -> None:
    profile = tmp_path / HOST_PROFILES["copilot"].path
    profile.parent.mkdir(parents=True)
    profile.write_text("existing skill", encoding="utf-8")
    error = _install(tmp_path, "install", "--host", "cursor", status=2)
    assert "another Kubrick discovery file exists" in error["error"]
    assert profile.read_text(encoding="utf-8") == "existing skill"
    profile.unlink()
    _install(tmp_path, "install", "--host", "copilot")
    profile.write_text("operator edit", encoding="utf-8")
    error = _install(tmp_path, "uninstall", status=2)
    assert "has edits" in error["error"]
    assert profile.read_text(encoding="utf-8") == "operator edit"


def test_interrupted_switch_recovers_under_the_same_lock(tmp_path: Path, monkeypatch) -> None:
    _install(tmp_path, "install", "--host", "codex")
    store = tmp_path / ".kubrick" / "host-install"
    original = host_install._write

    def fail_activation(path: Path, data: bytes) -> None:
        if path == store / "active.json":
            raise OSError("simulated interruption after publishing the new discovery file")
        original(path, data)

    with monkeypatch.context() as patch:
        patch.setattr(host_install, "_write", fail_activation)
        assert host_install.main(["update", "--project", str(tmp_path), "--host", "kiro"]) == 2
    with host_install._lock(store, create=False):
        error = _install(tmp_path, "doctor", status=2)
        assert "another Kubrick installation operation is running" in error["error"]
    assert "interrupted" in _install(tmp_path, "doctor", status=2)["error"]
    assert _install(tmp_path, "update", "--host", "kiro")["host"] == "kiro"
    assert not (store / "pending.json").exists()
    assert (tmp_path / HOST_PROFILES["kiro"].path).is_file()
    assert not (tmp_path / HOST_PROFILES["codex"].path).exists()


def test_installed_stdio_and_cli_resolve_project_from_an_unrelated_cwd(tmp_path: Path) -> None:
    project = tmp_path / "project"
    project.mkdir()
    install = _install(project, "install", "--host", "aider")
    for command in (
        install["mcp_command"], [*install["cli_command"], "do", "mcp", "--action", "serve"],
    ):
        listed, called = _send_mcp(
            command, tmp_path,
            {"intent": "check", "action": "manifest", "args": ["--output", "manifest.json"]},
        )
        tool, = listed["result"]["tools"]
        intents = tool["inputSchema"]["properties"]["intent"]["enum"]
        assert "check" in intents
        assert all(name not in intents for name in ("wizard", "mcp"))
        assert called["result"]["structuredContent"]["status"] == "OK"
        assert (project / "manifest.json").is_file()
        assert not (tmp_path / "manifest.json").exists()
        (project / "manifest.json").unlink()
    escaped = subprocess.run(
        [*install["cli_command"], "do", "check", "--action", "manifest", "--output", "../x.json"],
        cwd=tmp_path, text=True, capture_output=True, timeout=30,
    )
    assert escaped.returncode == 2
    assert not (tmp_path / "x.json").exists()
    _install(project, "uninstall")
    assert not Path(install["payload"]).exists()


def test_stdio_uses_packaged_routes_and_native_argument_parsers(tmp_path: Path) -> None:
    project = tmp_path / "project"
    project.mkdir()
    case = {
        "id": "one", "project": "story", "source_take": "one", "lock": "light",
        "label": "clean", "split": "holdout", "reviewer": "fixture", "rights": "synthetic",
        "views": ["visible"], "adjudication": "fixture",
    }
    manifest = {
        "version": "kubrick-holdout/1", "judge_configuration": {"mode": "fixture"},
        "synthetic": True, "cases": [case],
    }
    (project / "draft.json").write_text(json.dumps(manifest), encoding="utf-8")
    (project / "brief.yaml").write_bytes(
        (ROOT / "examples/authority-transfer-storyboard/brief.yaml").read_bytes(),
    )
    command = [
        sys.executable, str(ROOT / "scripts" / "mcp_kubrick_server.py"),
        "--project", str(project),
    ]
    listed, skill, benchmark, retrieval, out_of_scope, abbreviated, editor = _send_mcp(
        command, tmp_path,
        {"intent": "check", "action": "skill"},
        {"intent": "bundle", "action": "benchmark", "args": [
            "freeze", "--input", "draft.json", "--out", "frozen.json",
        ]},
        {"intent": "retrieve", "args": ["--brief", "brief.yaml", "--show-routes"]},
        {"intent": "check", "action": "manifest", "args": ["--output=../escape.json"]},
        {"intent": "check", "action": "manifest", "args": ["--outp", "escape.json"]},
        {"intent": "bundle", "action": "review", "args": ["--decision-file=../escape.json"]},
    )
    schema = listed["result"]["tools"][0]["inputSchema"]
    intent_options = {
        clause["properties"]["intent"]["const"]: clause["properties"]["action"]["enum"]
        for clause in schema["oneOf"]
    }
    assert "skill" in intent_options["check"]
    assert "benchmark" in intent_options["bundle"]
    for response in (skill, benchmark, retrieval):
        assert response["result"]["isError"] is False, response["result"]
    assert json.loads((project / "frozen.json").read_text(encoding="utf-8"))["freeze_sha256"]
    assert out_of_scope["result"]["structuredContent"]["code"] == "MCP_ARG_POLICY"
    assert abbreviated["result"]["isError"] is True
    assert editor["result"]["structuredContent"]["code"] == "MCP_ARG_POLICY"
    assert not (tmp_path / "escape.json").exists()
    assert not (project / "escape.json").exists()
