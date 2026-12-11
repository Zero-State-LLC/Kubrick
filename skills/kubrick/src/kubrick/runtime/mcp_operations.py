"""Resolve stdio operations through the installed CLI manifest and router."""

from __future__ import annotations

import re
from typing import Any

from kubrick.paths import SCRIPTS
from kubrick.runtime.io_safety import PathSafetyError

_FLAG = re.compile(r"--[a-z][a-z0-9_-]*")
_RESERVED = frozenset({"--action", "--surface-action", "--help"})


def available_operations(intents: dict[str, Any]) -> set[tuple[str, str]]:
    return {
        (intent, action)
        for intent, spec in intents.items()
        if intent not in {"mcp", "wizard"}
        for action, script in spec["actions"].items()
        if (intent != "telemetry" or action in {"status", "preview"})
        and (SCRIPTS / script).is_file()
    }


def validate_tokens(raw: object) -> list[str]:
    if raw is None:
        return []
    if not isinstance(raw, list) or any(not isinstance(item, str) for item in raw):
        raise PathSafetyError("args must be a list of strings")
    for item in raw:
        if "\x00" in item or item == "-h":
            raise PathSafetyError(f"disallowed argument: {item!r}")
        if item.startswith("--"):
            flag = item.partition("=")[0]
            if flag in _RESERVED or not _FLAG.fullmatch(flag):
                raise PathSafetyError(f"disallowed option: {flag!r}")
        elif item.startswith("-") and len(item) > 1 and not item[1].isdigit():
            raise PathSafetyError(f"unsupported short option: {item!r}")
    return raw
