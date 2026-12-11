#!/usr/bin/env python3
"""Portable project-local Kubrick profile installer."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from kubrick.runtime.host_install import main  # noqa: E402

if __name__ == "__main__":
    raise SystemExit(main())
