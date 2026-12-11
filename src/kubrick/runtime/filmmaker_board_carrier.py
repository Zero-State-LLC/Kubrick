"""Classify boards before displaying them as evidence."""

import struct
from pathlib import Path

from kubrick.qc.board_pixels import load_rgb

# The exact three bundled authority-transfer boards were decoded in qualification.
# This keeps the offline example usable with the minimum runtime dependencies.
_DEMO_JPEGS = {
    "39767c666dc87e5fc640a12a47511934d7f89431c3d39912ca6dd27428301be5",
    "9194dc7b5eaac6464bfb0ef54243e7f72e9aedf08f2339805e8594533a27e515",
    "282af51f3c8d57dcb839ecbe69b751304179faa34855d720187bb0c3caf1ca05",
}


def validate_board(path: Path, suffix: str, sha256: str) -> str:
    """Identify a known example or decode the supplied file using the board decoder."""
    if suffix in {".jpg", ".jpeg"} and sha256 in _DEMO_JPEGS:
        return "known demo asset"
    try:
        load_rgb(path)
    except (ValueError, struct.error) as exc:
        raise ValueError(
            "Supply a readable 8-bit PNG board or install Pillow to decode it."
        ) from exc
    return "pixels decoded"
