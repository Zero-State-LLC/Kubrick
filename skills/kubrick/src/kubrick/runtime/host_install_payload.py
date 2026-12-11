"""Inventory and validate the files in a portable Kubrick payload."""

from __future__ import annotations

import hashlib
import os
import shutil
import stat
from collections.abc import Iterator
from pathlib import Path

_PAYLOAD_DIRS = (
    "assets", "docs", "evals", "examples", "intent", "references", "schemas",
    "scripts", "src", "templates", "tools",
)
_PAYLOAD_FILES = (
    "AGENTS.md", "CHANGELOG.md", "CLAUDE.md", "CONTRIBUTING.md", "LICENSE",
    "LICENSE_POLICY.md", "QUICKSTART.md", "README.md", "SECURITY.md", "SKILL.md",
    "VERSION", "install.ps1", "install.sh", "kubrick.manifest.yaml", "pyproject.toml",
    "requirements-ci.txt", "requirements-qc.txt", "requirements.txt", "skills.sh.json",
)
_SUFFIXES = frozenset({
    ".csv", ".example", ".jpg", ".json", ".jsonl", ".md", ".mp4", ".png", ".ps1",
    ".py", ".sh", ".svg", ".toml", ".txt", ".yaml", ".yml",
})
_EXTENSIONLESS = frozenset({
    "tools/board_vision/kubrick-vlm",
    "tools/board_vision/kubrick-vlm-proxy",
})


class InstallError(ValueError):
    """Report a preflight, ownership, or activation failure."""


def revision_inventory(root: Path) -> str:
    """Fingerprint the whole revision, including the venv and unrecognised file types."""
    digest = hashlib.sha256()

    def visit(directory: Path) -> None:
        for path in sorted(directory.iterdir(), key=lambda item: item.name):
            info = path.lstat()
            digest.update(os.fsencode(path.relative_to(root).as_posix()) + b"\0")
            digest.update(str(info.st_mode).encode() + b"\0")
            if stat.S_ISLNK(info.st_mode) or getattr(info, "st_file_attributes", 0) & 0x400:
                # Junctions and symlinks are entries. Never walk their targets.
                digest.update(os.fsencode(os.readlink(path)) + b"\0")
            elif stat.S_ISDIR(info.st_mode):
                visit(path)
            elif stat.S_ISREG(info.st_mode):
                content = hashlib.sha256()
                with path.open("rb") as stream:
                    for block in iter(lambda: stream.read(1024 * 1024), b""):
                        content.update(block)
                digest.update(content.digest())
            else:
                raise InstallError(f"cannot inventory special file: {path}")

    visit(root)
    return digest.hexdigest()


def owned_path(root: Path, relative: str) -> Path:
    path = root / relative
    if not path.is_relative_to(root) or path.resolve() != path:
        raise InstallError(f"linked or escaping installation path: {path}")
    return path


def _files(source: Path) -> Iterator[Path]:
    for name in _PAYLOAD_FILES:
        path = source / name
        if path.is_file():
            yield path
    for name in _PAYLOAD_DIRS:
        for base, directories, files in os.walk(source / name):
            directory = Path(base)
            directories[:] = sorted(
                item for item in directories
                if not item.startswith(".") and item != "__pycache__"
            )
            for filename in sorted(files):
                path = directory / filename
                extensionless = path.relative_to(source).as_posix() in _EXTENSIONLESS
                if filename.startswith(".") or (path.suffix not in _SUFFIXES and not extensionless):
                    continue
                yield path


def payload_digest(source: Path, payload: Path | None = None) -> str:
    digest = hashlib.sha256()
    for item in _files(source):
        relative = item.relative_to(source)
        origin = owned_path(source, relative.as_posix())
        data = origin.read_bytes()
        digest.update(relative.as_posix().encode("utf-8") + b"\0")
        digest.update(hashlib.sha256(data).digest())
        if payload is not None:
            target = payload / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
            shutil.copymode(origin, target)
    return digest.hexdigest()
