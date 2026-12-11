"""Select a project independently of the launcher's working directory."""

from __future__ import annotations

import os
from pathlib import Path


def project_root() -> Path:
    configured = os.environ.get("KUBRICK_PROJECT_DIR", "").strip()
    return Path(configured).expanduser().resolve() if configured else Path.cwd().resolve()


def resolve_project(raw: str) -> Path:
    if not raw.strip():
        raise ValueError("project directory is empty")
    root = Path(raw).expanduser().resolve(strict=True)
    if not root.is_dir():
        raise ValueError(f"project path is not a directory: {root}")
    return root


def select_project(argv: list[str], *, pin_default: bool = False) -> list[str]:
    """Consume a leading global --project option, then pin child path resolution."""
    explicit = None
    if argv and argv[0] == "--project":
        if len(argv) < 2 or argv[1].startswith("--"):
            raise ValueError("--project requires a directory")
        explicit, argv = argv[1], argv[2:]
    elif argv and argv[0].startswith("--project="):
        explicit, argv = argv[0].partition("=")[2], argv[1:]
    if explicit is not None:
        root = resolve_project(explicit)
    elif pin_default or os.environ.get("KUBRICK_PROJECT_DIR", "").strip():
        root = resolve_project(str(project_root()))
    else:
        return argv
    os.environ["KUBRICK_PROJECT_DIR"] = str(root)
    os.environ["KUBRICK_CALLER_CWD"] = str(root)
    return argv
