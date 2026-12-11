"""Project-local discovery locations for the portable Kubrick edition."""

from __future__ import annotations

import json
import os
import shlex
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class HostProfile:
    path: str
    discovery: str = "workspace skill"

    def render(self, project: Path, payload: Path, python: Path) -> str:
        cli = [
            str(python), "-B", str(payload / "scripts" / "kubrick.py"),
            "--project", str(project),
        ]
        server = [
            str(python), "-B", str(payload / "scripts" / "mcp_kubrick_server.py"),
            "--project", str(project),
        ]
        lines = []
        if self.discovery == "workspace skill":
            lines.extend([
                "---",
                "name: kubrick",
                "description: Develop, review, and package film scenes with Kubrick.",
                "---",
                "",
            ])
        lines.extend([
            "# Kubrick",
            "",
            f"Read the [Kubrick skill contract]({(payload / 'SKILL.md').as_uri()}).",
            "Use the contract and references for creative guidance and the CLI for execution.",
            "Keep creative artifacts PROPOSED until the operator explicitly promotes them.",
            "",
            "List available CLI operations with:",
            "",
            f"```{'powershell' if os.name == 'nt' else 'sh'}",
            _shell_command([*cli, "help"]),
            "```",
            "",
            "For an optional stdio MCP client, use this executable and argument list:",
            "",
            "```json",
            json.dumps({"command": server[0], "args": server[1:]}, indent=2),
            "```",
            "",
        ])
        if self.discovery == "explicit read":
            lines.extend([
                "Load this guide with Aider's `--read` option:",
                "",
                f"```{'powershell' if os.name == 'nt' else 'sh'}",
                _shell_command(["aider", "--read", str(project / self.path)]),
                "```",
                "",
            ])
        return "\n".join(lines)


def _shell_command(argv: list[str]) -> str:
    if os.name == "nt":
        return "& " + " ".join("'" + arg.replace("'", "''") + "'" for arg in argv)
    return shlex.join(argv)


HOST_PROFILES = {
    "codex": HostProfile(".agents/skills/kubrick/SKILL.md"),
    "claude": HostProfile(".claude/skills/kubrick/SKILL.md"),
    "copilot": HostProfile(".github/skills/kubrick/SKILL.md"),
    "cursor": HostProfile(".cursor/skills/kubrick/SKILL.md"),
    "gemini": HostProfile(".gemini/skills/kubrick/SKILL.md"),
    "cline": HostProfile(".cline/skills/kubrick/SKILL.md"),
    "windsurf": HostProfile(".windsurf/skills/kubrick/SKILL.md"),
    "opencode": HostProfile(".opencode/skills/kubrick/SKILL.md"),
    "junie": HostProfile(".junie/skills/kubrick/SKILL.md"),
    "kiro": HostProfile(".kiro/skills/kubrick/SKILL.md"),
    "grok": HostProfile(".grok/skills/kubrick/SKILL.md"),
    "hermes": HostProfile(".hermes/skills/kubrick/SKILL.md"),
    "aider": HostProfile(".kubrick/AIDER.md", discovery="explicit read"),
}
