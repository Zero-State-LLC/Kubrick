"""Load symbolic-interpretation fixtures. Not a test module."""

from __future__ import annotations

import copy
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "evals" / "symbolic-interpretation"


def load_packet(name: str = "clear.yaml") -> dict[str, object]:
    loaded = yaml.safe_load((FOLDER / name).read_text(encoding="utf-8"))
    if not isinstance(loaded, dict):
        raise AssertionError(f"{name} is not a mapping")
    return loaded


def cloned() -> dict[str, object]:
    return copy.deepcopy(load_packet())
