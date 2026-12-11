"""Generate the Hermes mirror from the root payload, also on native Windows."""

from __future__ import annotations

import os
import shutil
import tempfile
from pathlib import Path

from kubrick.paths import SKILL_ROOT

OMIT = {
    ".git",
    ".github",
    ".venv",
    "skills",
    "out",
    "dist",
    "__pycache__",
    "tests",
    ".mypy_cache",
    ".ruff_cache",
    ".pytest_cache",
    "PR_BODY.md",
    "PR_BODY_HARDENING.md",
    "PUSH_INSTRUCTIONS.md",
}


def generate(root: Path, dest: Path):
    root, dest = root.resolve(), dest.resolve()
    if root.is_relative_to(dest) or (dest.is_relative_to(root) and dest != root / "skills/kubrick"):
        raise ValueError("destination overlaps the source payload")
    if dest.exists() and any(dest.iterdir()) and not (dest / "kubrick.manifest.yaml").is_file():
        raise ValueError("destination must be empty or an existing Kubrick mirror")
    dest.parent.mkdir(parents=True, exist_ok=True)

    def ignore(directory, names):
        excluded = (
            OMIT | {"sync_hub_skill.sh", "package_optional_skill.sh"}
            if (Path(directory) == root / "scripts")
            else OMIT
        )
        return {n for n in names if n in excluded or n.endswith(".pyc")}

    with tempfile.TemporaryDirectory(dir=dest.parent) as folder:
        stage, old = Path(folder) / "stage", Path(folder) / "previous"
        shutil.copytree(root, stage, ignore=ignore)
        if dest.exists():
            dest.rename(old)
        try:
            if (old / ".venv").is_dir():
                (old / ".venv").rename(stage / ".venv")
            stage.rename(dest)
        except OSError:
            if (stage / ".venv").exists():
                (stage / ".venv").rename(old / ".venv")
            if old.exists():
                old.rename(dest)
            raise


def main():
    target = Path(os.environ.get("KUBRICK_HUB_DEST", SKILL_ROOT / "skills/kubrick"))
    generate(SKILL_ROOT, target)
    print(f"Generated {target}")


if __name__ == "__main__":
    main()
