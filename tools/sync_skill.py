"""Regenerate the Hermes payload using the same implementation as the shell launcher."""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))
from kubrick.runtime.sync_hub import main  # noqa: E402

if __name__ == "__main__":
    main()
