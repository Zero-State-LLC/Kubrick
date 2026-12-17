"""Diegetic audio cue continuity across storyboard beats.

Ambience and music beds persist. Dialogue, foley, and SFX are one-shot
unless a cue sets persist. The first beat establishes the set. Later beats
must explain every persisted entrance, exit, and state change.

Dialogue clearance in this module is the music bed layer alone. A bed
under dialogue uses the ducked mix floor of -12 dB (`DIALOGUE_DUCK_DB`).
SFX and ambience are not ducked by that check. The v4 delivery rule is
separate: the summed added bed (music + SFX + ambience) stays at least
-15 dB under dialogue over the whole file. This module does not score
that sum.
"""
from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass

from kubrick.runtime.value_coerce import as_mapping, as_number

# Music-bed layer only. The v4 whole-file sum (music + SFX + ambience)
# stays at least -15 dB under dialogue and is not scored here.
DIALOGUE_DUCK_DB = -12.0
_KINDS = frozenset({"dialogue", "foley", "sfx", "ambience", "music_bed"})
_CUE_STATES = frozenset({"playing", "ducked", "absent"})
_CHANGES = frozenset({"start", "stop", "duck", "unduck", "replace"})
_PERSIST = {
    "ambience": True,
    "music_bed": True,
    "dialogue": False,
    "foley": False,
    "sfx": False,
}


@dataclass(frozen=True)
class _Cue:
    cue_id: str
    kind: str
    state: str
    declared_change: str | None
    persist: bool
    replaces: str | None
    duck_db: float | None
    duck_db_set: bool


@dataclass(frozen=True)
class _Beat:
    beat_id: str
    inherit: bool
    cues: tuple[_Cue, ...]


def _error(
    code: str,
    message: str,
    beat_id: str | None = None,
    cue_id: str | None = None,
) -> dict[str, object]:
    row: dict[str, object] = {"code": code, "message": message}
    if beat_id is not None:
        row["beat_id"] = beat_id
    if cue_id is not None:
        row["cue_id"] = cue_id
    return row


def _result(
    status: str,
    errors: list[dict[str, object]],
    transitions: list[dict[str, object]],
    storyboard_id: object,
) -> dict[str, object]:
    return {
        "storyboard_id": storyboard_id,
        "status": status,
        "errors": errors,
        "transitions": transitions,
    }


def _text(value: object) -> str | None:
    if not isinstance(value, str) or not value.strip():
        return None
    return value.strip()


def _parse_cue(raw: object, beat_id: str) -> tuple[_Cue | None, dict[str, object] | None]:
    row = as_mapping(raw)
    if row is None:
        return None, _error("CONTRACT_INVALID", "an audio cue is not an object", beat_id)
    cue_id = _text(row.get("cue_id"))
    kind = row.get("kind")
    state = row.get("state")
    kind_ok = isinstance(kind, str) and kind in _KINDS
    state_ok = isinstance(state, str) and state in _CUE_STATES
    if cue_id is None or not kind_ok or not state_ok:
        return None, _error(
            "CONTRACT_INVALID", "audio cue id, kind, or state is not usable", beat_id, cue_id,
        )
    change = row.get("declared_change")
    if change is not None and (not isinstance(change, str) or change not in _CHANGES):
        return None, _error("CONTRACT_INVALID", "declared audio change is unknown", beat_id, cue_id)
    declared = change if isinstance(change, str) else None
    raw_persist = row.get("persist")
    if isinstance(raw_persist, bool):
        persist = raw_persist
    elif "persist" in row:
        return None, _error("CONTRACT_INVALID", "persist must be a boolean", beat_id, cue_id)
    else:
        persist = _PERSIST[str(kind)]
    replaces = row.get("replaces")
    if declared == "replace":
        if _text(replaces) is None:
            return None, _error(
                "CONTRADICTORY_CUE_CHANGE", "replace needs the cue it replaces", beat_id, cue_id,
            )
    elif "replaces" in row:
        return None, _error(
            "CONTRADICTORY_CUE_CHANGE", "replaces is set without a replace change", beat_id, cue_id,
        )
    duck_db: float | None = None
    duck_db_set = False
    if "clearance" in row:
        clearance = as_mapping(row.get("clearance"))
        if clearance is None or set(clearance) - {"duck_db"}:
            return None, _error(
                "CONTRACT_INVALID", "clearance is not a duck constraint", beat_id, cue_id,
            )
        if "duck_db" in clearance:
            number = as_number(clearance.get("duck_db"))
            if number is None:
                return None, _error("CONTRACT_INVALID", "duck_db is not a number", beat_id, cue_id)
            duck_db = number
            duck_db_set = True
    assert isinstance(kind, str) and isinstance(state, str)
    return _Cue(
        cue_id, kind, state, declared, persist,
        _text(replaces) if declared == "replace" else None,
        duck_db, duck_db_set,
    ), None


def _parse_beat(raw: object, index: int) -> tuple[_Beat | None, dict[str, object] | None]:
    row = as_mapping(raw)
    if row is None:
        return None, _error("CONTRACT_INVALID", f"beat {index} is not an object")
    beat_name = _text(row.get("beat_id"))
    frame_name = _text(row.get("frame_id"))
    if beat_name and frame_name and beat_name != frame_name:
        return None, _error("CONTRACT_INVALID", "beat_id and frame_id disagree")
    beat_id = beat_name or frame_name
    if beat_id is None:
        return None, _error("CONTRACT_INVALID", f"beat {index} lacks a beat id")
    if "audio_cues" not in row:
        return _Beat(beat_id, True, ()), None
    cues = row.get("audio_cues")
    if not isinstance(cues, list):
        return None, _error("CONTRACT_INVALID", "audio_cues is not a list", beat_id)
    parsed: list[_Cue] = []
    seen: set[str] = set()
    for item in cues:
        cue, error = _parse_cue(item, beat_id)
        if error is not None or cue is None:
            return None, error
        if cue.cue_id in seen:
            return None, _error("CONTRACT_INVALID", "duplicate audio cue id", beat_id, cue.cue_id)
        seen.add(cue.cue_id)
        parsed.append(cue)
    return _Beat(beat_id, False, tuple(parsed)), None


def _by_id(cues: tuple[_Cue, ...]) -> dict[str, _Cue]:
    return {cue.cue_id: cue for cue in cues}


def _active(cues: Mapping[str, _Cue]) -> dict[str, _Cue]:
    return {
        cue_id: cue
        for cue_id, cue in cues.items()
        if cue.persist and cue.state in {"playing", "ducked"}
    }


def _expected_change(previous: str, current: str) -> str | None:
    if previous == "playing" and current == "ducked":
        return "duck"
    if previous == "ducked" and current == "playing":
        return "unduck"
    return None


def _clearance(beat: _Beat, cues: Mapping[str, _Cue]) -> list[dict[str, object]]:
    """Score the music bed layer under dialogue at `DIALOGUE_DUCK_DB`.

    SFX and ambience are not part of this check. The v4 whole-file sum
    (music + SFX + ambience) at -15 dB under dialogue is a delivery rule
    this function does not score.
    """
    if not any(cue.kind == "dialogue" and cue.state == "playing" for cue in cues.values()):
        return []
    errors: list[dict[str, object]] = []
    for cue in cues.values():
        if cue.kind != "music_bed" or cue.state == "absent":
            continue
        ducked_too_little = cue.duck_db_set and (
            cue.duck_db is None or cue.duck_db > DIALOGUE_DUCK_DB
        )
        shallow = cue.state == "playing" or ducked_too_little
        if shallow:
            errors.append(_error(
                "DIALOGUE_CLEARANCE",
                f"music bed {cue.cue_id} is not ducked to {DIALOGUE_DUCK_DB:g} dB under dialogue",
                beat.beat_id,
                cue.cue_id,
            ))
    return errors


def _establish(
    beat: _Beat,
) -> tuple[dict[str, _Cue], list[dict[str, object]], dict[str, object] | None]:
    current: dict[str, _Cue] = {}
    for cue in beat.cues:
        if cue.state == "absent" or cue.declared_change not in {None, "start"}:
            return {}, [], _error(
                "CONTRADICTORY_CUE_CHANGE",
                "the first beat can only establish playing or ducked cues",
                beat.beat_id,
                cue.cue_id,
            )
        current[cue.cue_id] = cue
    return current, _clearance(beat, current), None


def _advance(
    prior: Mapping[str, _Cue], beat: _Beat,
) -> tuple[dict[str, _Cue], list[dict[str, object]], dict[str, object] | None]:
    if beat.inherit:
        inherited = dict(prior)
        return inherited, _clearance(beat, inherited), None
    declared = _by_id(beat.cues)
    replaced = {
        cue.replaces for cue in beat.cues if cue.declared_change == "replace" and cue.replaces
    }
    errors: list[dict[str, object]] = []
    current: dict[str, _Cue] = {}
    for cue_id, old in prior.items():
        if cue_id in replaced:
            kept = declared.get(cue_id)
            if kept is not None and kept.state != "absent":
                return {}, [], _error(
                    "CONTRADICTORY_CUE_CHANGE",
                    "a replaced cue is still active",
                    beat.beat_id,
                    cue_id,
                )
            continue
        now = declared.get(cue_id)
        if now is None:
            errors.append(_error(
                "UNEXPLAINED_AUDIO_RESET",
                f"persisted cue {cue_id} disappeared without a declared change",
                beat.beat_id,
                cue_id,
            ))
            continue
        if now.state == "absent":
            if now.declared_change != "stop":
                if now.declared_change is None:
                    errors.append(_error(
                        "UNEXPLAINED_AUDIO_RESET",
                        f"persisted cue {cue_id} went absent without a stop",
                        beat.beat_id,
                        cue_id,
                    ))
                else:
                    return {}, [], _error(
                        "CONTRADICTORY_CUE_CHANGE",
                        f"persisted cue {cue_id} declares {now.declared_change} while absent",
                        beat.beat_id,
                        cue_id,
                    )
            continue
        if now.state != old.state:
            expected = _expected_change(old.state, now.state)
            if now.declared_change != expected:
                if now.declared_change is None:
                    errors.append(_error(
                        "UNEXPLAINED_AUDIO_RESET",
                        f"persisted cue {cue_id} changed state without a declaration",
                        beat.beat_id,
                        cue_id,
                    ))
                else:
                    return {}, [], _error(
                        "CONTRADICTORY_CUE_CHANGE",
                        f"persisted cue {cue_id} declares {now.declared_change}",
                        beat.beat_id,
                        cue_id,
                    )
        elif now.declared_change is not None:
            return {}, [], _error(
                "CONTRADICTORY_CUE_CHANGE",
                f"persisted cue {cue_id} declares a change that did not happen",
                beat.beat_id,
                cue_id,
            )
        elif now.kind != old.kind:
            errors.append(_error(
                "UNEXPLAINED_AUDIO_RESET",
                f"persisted cue {cue_id} changed kind",
                beat.beat_id,
                cue_id,
            ))
        current[cue_id] = now
    for cue_id, now in declared.items():
        if cue_id in prior or now.state == "absent":
            if cue_id not in prior and now.state == "absent":
                return {}, [], _error(
                    "CONTRADICTORY_CUE_CHANGE",
                    f"cue {cue_id} stops without having been active",
                    beat.beat_id,
                    cue_id,
                )
            continue
        if now.declared_change == "replace":
            if now.replaces not in prior:
                return {}, [], _error(
                    "CONTRADICTORY_CUE_CHANGE",
                    f"cue {cue_id} does not replace an active cue",
                    beat.beat_id,
                    cue_id,
                )
            current[cue_id] = now
            continue
        if not now.persist:
            if now.declared_change not in {None, "start"}:
                return {}, [], _error(
                    "CONTRADICTORY_CUE_CHANGE",
                    f"one-shot cue {cue_id} declares {now.declared_change}",
                    beat.beat_id,
                    cue_id,
                )
            current[cue_id] = now
            continue
        if now.declared_change != "start":
            errors.append(_error(
                "UNEXPLAINED_AUDIO_RESET",
                f"persisted cue {cue_id} started without a declaration",
                beat.beat_id,
                cue_id,
            ))
        current[cue_id] = now
    errors.extend(_clearance(beat, current))
    return current, errors, None


def _beats(
    document: Mapping[str, object],
) -> tuple[object, list[object] | None, dict[str, object] | None]:
    if "beats" in document and "frames" in document:
        return document.get("storyboard_id"), None, _error(
            "CONTRACT_INVALID", "audio cues name both beats and frames",
        )
    if "beats" in document:
        raw = document.get("beats")
    elif "frames" in document:
        raw = document.get("frames")
    else:
        return document.get("storyboard_id"), None, _error(
            "CONTRACT_INVALID", "audio cues need beats or frames",
        )
    if not isinstance(raw, list) or not raw:
        return document.get("storyboard_id"), None, _error(
            "CONTRACT_INVALID", "audio cues need at least one beat",
        )
    return document.get("storyboard_id"), list(raw), None


def validate_audio_cues(document: object) -> dict[str, object]:
    """Return VALID, INVALID, or NOT_COMPUTABLE for one storyboard."""
    if not isinstance(document, Mapping):
        return _result(
            "NOT_COMPUTABLE",
            [_error("CONTRACT_INVALID", "audio cue document is not an object")],
            [],
            None,
        )
    storyboard_id, raw, error = _beats(document)
    if error is not None or raw is None:
        return _result(
            "NOT_COMPUTABLE",
            [error or _error("CONTRACT_INVALID", "audio cues are missing")],
            [],
            storyboard_id,
        )
    parsed: list[_Beat] = []
    for index, item in enumerate(raw, start=1):
        beat, problem = _parse_beat(item, index)
        if problem is not None or beat is None:
            return _result(
                "NOT_COMPUTABLE",
                [problem or _error("CONTRACT_INVALID", "beat is missing")],
                [],
                storyboard_id,
            )
        parsed.append(beat)
    prior: dict[str, _Cue] = {}
    errors: list[dict[str, object]] = []
    transitions: list[dict[str, object]] = []
    for index, beat in enumerate(parsed):
        if index == 0:
            current, beat_errors, fatal = _establish(beat)
        else:
            current, beat_errors, fatal = _advance(prior, beat)
            if fatal is None:
                transitions.append({
                    "from": parsed[index - 1].beat_id,
                    "to": beat.beat_id,
                    "carried_out": sorted(_active(current)),
                    "status": "INVALID" if beat_errors else "VALID",
                })
        if fatal is not None:
            return _result("NOT_COMPUTABLE", [fatal], [], storyboard_id)
        errors.extend(beat_errors)
        prior = _active(current)
    status = "INVALID" if errors else "VALID"
    return _result(status, errors, transitions, storyboard_id)
