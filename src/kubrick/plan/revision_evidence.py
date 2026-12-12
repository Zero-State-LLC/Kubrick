"""Content identities for shot artifacts and their continuity dependencies."""

from pathlib import Path
from urllib.parse import urlsplit

from kubrick.gates.board_image_plan import identity_views, on_screen
from kubrick.plan.storyboard import characters_of
from kubrick.qc.board_pixels import file_sha256
from kubrick.runtime.io_safety import resolve_bounded_path
from kubrick.runtime.runtime_identity import value_digest

VERSION = "shot-artifacts/3"
# Board, provider packet, and take inputs retain their prior identities.
MEDIA_KEY_VERSION = "shot-artifacts/2"
ARTIFACTS = ("provider_packet", "board", "take", "editorial")
_TIMING = ("duration_seconds", "durationSeconds", "duration")
_TAKE = (
    "action", "videoPrompt",
    "video_prompt", "sound", "audio", "audio_sound", "speech_lines", "dialogue",
    "lines", "speech", "end_framing",
)
_EDITORIAL = ("title", "cut", "join", "trim", "duration_frames", "rate", "delivery")
_CARRIERS = {"asset", "board_image", "reference_images", "referenceImages", "url"}


class CarrierIdentities:
    """Resolve carrier bytes within the project and skill read boundaries."""

    def __init__(self, base: Path | None, root: Path | None):
        self.base = base
        self.root = root or base
        self.cache: dict[str, dict[str, str]] = {}

    def __call__(self, value, *, reference=False):
        if isinstance(value, dict):
            return {
                key: self(item, reference=key in _CARRIERS or (reference and key == "path"))
                for key, item in value.items()
            }
        if isinstance(value, list):
            return [self(item, reference=reference) for item in value]
        if not reference or not isinstance(value, str) or not value or self.base is None:
            return value
        if value not in self.cache:
            self.cache[value] = {"unresolved_reference": value}
            try:
                path = Path(value)
                if not value.startswith(("//", "\\\\")) and (
                    path.drive or not urlsplit(value).scheme
                ):
                    local = resolve_bounded_path(
                        self.base / path, root=self.root, enforce_project=True,
                    )
                    if local.is_file():
                        self.cache[value] = {"sha256": file_sha256(local)}
            except (OSError, ValueError, RuntimeError):
                pass
        return self.cache[value]


def _fields(source, names):
    return {key: source[key] for key in names if key in source}


def artifact_keys(
    shot, facts, frame, authored, public, shared, document, prior, source, carrier,
    *, cut_range=None,
):
    """Follow board-to-take-to-editorial reuse, including typed dependencies on earlier beats."""
    visual = {**public}
    inputs = {**authored, **frame, **public}
    motion = _fields(inputs, _TAKE)
    editorial = _fields(inputs, _EDITORIAL)
    if cut_range is not None:
        editorial["source_range"] = cut_range
    duration = next((source[key] for source in (public, frame, authored)
                     for key in _TIMING if key in source), None)
    if isinstance(duration, (int, float)) and not isinstance(duration, bool):
        duration = float(duration)
    for name in (*_TAKE, *_TIMING, *_EDITORIAL, "source_graph_id", "ordinal", "frame_id"):
        visual.pop(name, None)
    visual.update(
        _fields(inputs, (
            "board_image", "board_view", "start_frame", "reference_images", "cast", "camera",
            "framing", "location_ref", "screen_side", "wardrobe",
        ))
    )
    characters = characters_of(document)
    refs = {}
    if carrier.base is not None:
        refs = {
            name: [
                carrier(str(path), reference=True)
                for path in identity_views(characters[name], carrier.base)
            ]
            for name in on_screen({**authored, **frame}, list(characters))
            if characters[name].get("ref_pack")
        }
    own_board = value_digest([
        MEDIA_KEY_VERSION, shot, {k: v for k, v in facts.items() if k != "prior_state"},
        carrier(visual),
        shared, refs, [name for name, _ in prior],
    ])
    own_take = value_digest([own_board, duration, motion])
    own_edit = value_digest([own_take, editorial, document.get("delivery")])
    direct = {"provider_packet": own_take, "board": own_board, "take": own_take,
              "editorial": own_edit}
    upstream = {
        "board": [(name, keys.get("board")) for name, keys in prior],
        "take": [(name, keys.get("take")) for name, keys in prior],
        "editorial": [(name, keys.get("editorial")) for name, keys in prior],
    }
    if source:
        upstream["board"].append(source)
    board = value_digest([own_board, upstream["board"]])
    take = value_digest([own_take, board, upstream["take"]])
    edit = value_digest([own_edit, take, upstream["editorial"]])
    current = {"provider_packet": value_digest([MEDIA_KEY_VERSION, "provider_packet", board, take]),
               "board": board, "take": take, "editorial": edit}
    return current, direct
