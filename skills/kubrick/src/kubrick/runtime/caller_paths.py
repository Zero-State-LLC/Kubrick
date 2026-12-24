#!/usr/bin/env python3
"""Resolve relative CLI path flags against the caller's working directory.

``kubrick.py`` runs routed scripts with the skill root as their cwd. A relative
``--input`` would otherwise be opened inside that root. Rewrite path flags to
absolute paths under ``KUBRICK_CALLER_CWD`` before dispatch.

``--brief`` and ``--evidence`` are paths on some surfaces and prose or labels
on others. Those values are rewritten only when they look like paths. Inline
briefs and ledger evidence labels stay as typed.
"""
from __future__ import annotations

import os
from pathlib import Path

from kubrick.runtime.io_safety import resolve_bounded_path

# Values of these flags are filesystem paths on every routed script.
PATH_FLAGS = frozenset(
    {
        "--adapter-packet",
        "--answers",
        "--artifact",
        "--artifact-root",
        "--board-judge-answers",
        "--bundle",
        "--cache",
        "--predictions",
        "--previous-review",
        "--compile-receipt",
        "--current",
        "--decision-file",
        "--design",
        "--expected",
        "--expected-state",
        "--fidelity-report",
        "--fit-verdicts",
        "--final",
        "--forge-bundle",
        "--forge-export",
        "--graph",
        "--grok-packet",
        "--input",
        "--script",
        "--jev-verdicts",
        "--ledger",
        "--observation",
        "--observation-input",
        "--out",
        "--output",
        "--packet",
        "--plan",
        "--previous",
        "--previous-report",
        "--project",
        "--receipt",
        "--receipt-output",
        "--report",
        "--retrieval-receipt",
        "--root",
        "--run-ledger",
        "--schema",
        "--source",
        "--storyboard",
        "--storyboard-plan",
        "--takes",
        "--write-ledger",
        "--write_ledger",
    }
)

# Same spelling is a path, inline prose, or a non-path label depending on surface.
AMBIGUOUS_PATH_FLAGS = frozenset({"--brief", "--evidence"})
WRITE_PATH_FLAGS = frozenset({
    "--artifact-root", "--cache", "--out", "--output", "--receipt-output",
    "--write-ledger", "--write_ledger",
})

_PATH_SUFFIXES = frozenset(
    {
        ".fountain",
        ".jpeg",
        ".jpg",
        ".json",
        ".markdown",
        ".md",
        ".mov",
        ".mp4",
        ".png",
        ".txt",
        ".webp",
        ".yaml",
        ".yml",
    }
)


def _root(cwd: str) -> Path:
    text = cwd.strip() or os.getcwd()
    return Path(text).expanduser().resolve()


def _inline_prose(value: str) -> bool:
    stripped = value.strip()
    if "\n" in value or "\x00" in value:
        return True
    if stripped.startswith("dramatic_problem"):
        return True
    return len(value) > 512


def _looks_like_path(value: str, root: Path) -> bool:
    try:
        if (root / Path(value).expanduser()).exists():
            return True
    except OSError:
        return False
    if any(char.isspace() for char in value):
        return False  # "day/night transition", "Create README.md": inline prose, not a path
    if "/" in value or "\\" in value or value.startswith((".", "~")):
        return True
    return Path(value).suffix.lower() in _PATH_SUFFIXES


def _is_path(flag: str, value: str, root: Path) -> bool:
    if value in {"", "-"} or "\n" in value or "\x00" in value:
        return False
    if flag in PATH_FLAGS:
        return True
    if flag not in AMBIGUOUS_PATH_FLAGS or _inline_prose(value):
        return False
    return Path(value).expanduser().is_absolute() or _looks_like_path(value, root)


def _path_value(flag: str, value: str, root: Path, project: Path | None) -> str:
    if not _is_path(flag, value, root):
        return value
    expanded = Path(value).expanduser()
    absolute = expanded if expanded.is_absolute() else root / expanded
    if project is not None:
        return str(resolve_bounded_path(
            absolute, for_write=flag in WRITE_PATH_FLAGS, root=project,
        ))
    return value if expanded.is_absolute() else str(absolute.resolve())


def project_path_value(flag: str, value: str, root: Path, *, force_path: bool) -> str:
    """Apply project containment to a value recognized by the route's parser."""
    if not force_path and flag not in PATH_FLAGS | AMBIGUOUS_PATH_FLAGS:
        return value
    if force_path:
        return str(resolve_bounded_path(value, for_write=flag in WRITE_PATH_FLAGS, root=root))
    return _path_value(flag, value, root, root)


def rewrite(argv: list[str], cwd: str, *, project: Path | None = None) -> list[str]:
    """Return ``argv`` with relative path-flag values made absolute under ``cwd``."""
    root = _root(cwd)
    out: list[str] = []
    index = 0
    limit = len(argv)
    while index < limit:
        token = argv[index]
        if token == "--":
            out.extend(argv[index:])
            break
        name, equals, inline = token.partition("=")
        tracked = name in PATH_FLAGS or name in AMBIGUOUS_PATH_FLAGS
        if tracked and equals:
            out.append(f"{name}={_path_value(name, inline, root, project)}")
            index += 1
            continue
        if tracked and index + 1 < limit and not argv[index + 1].startswith("--"):
            value = argv[index + 1]
            out.extend((token, _path_value(name, value, root, project)))
            index += 2
            continue
        out.append(token)
        index += 1
    return out
