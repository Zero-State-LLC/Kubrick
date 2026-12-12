"""Mapping input and bounded YAML output for graph and review commands."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from kubrick.runtime.io_safety import write_text_bounded
from kubrick.runtime.runtime_deps import yaml_dump, yaml_load


def load_mapping(path: str | Path) -> dict[str, object]:
    """Load a JSON (.json) or YAML (anything else) file that must contain a mapping."""
    file_path = Path(path)
    text = file_path.read_text(encoding="utf-8")
    result: object
    if file_path.suffix.lower() == ".json":
        result = json.loads(text)
    else:
        result = yaml_load(text)
    if not result:
        return {}
    if not isinstance(result, dict):
        raise ValueError(f"{path} must contain a mapping")
    return {str(key): val for key, val in result.items()}


def load_command_mapping(path: str | Path) -> dict[str, Any]:
    """Keep legacy commands' dynamic nested fields local to the command boundary."""
    return load_mapping(path)


def write_yaml(path: str, data: dict) -> None:
    """Always write YAML, even if the supplied path has a JSON suffix."""
    write_text_bounded(path, yaml_dump(data))


def emit_yaml(data: dict[str, Any], path: Path | None) -> None:
    """Echo the document even when the command also writes a file."""
    text = yaml_dump(data)
    if path:
        write_text_bounded(path, text)
    print(text)
