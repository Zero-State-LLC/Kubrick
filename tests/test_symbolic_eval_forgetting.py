"""Pressure and choice ledger: provenance first, then silent forgetting."""

from __future__ import annotations

from kubrick.symbolic_eval.forgetting import audit_forgetting

from symbolic_packets import cloned


def _ledger() -> dict[str, object]:
    packet = cloned()
    ledger = packet["ledger"]
    assert isinstance(ledger, dict)
    return ledger


def test_carried_pressure_is_clear() -> None:
    report = audit_forgetting(_ledger())
    assert report["status"] == "CLEAR"
    assert report["violations"] == []
    assert report["vlm_calls"] == 0


def test_later_appearance_without_the_pressure_is_forgetting() -> None:
    ledger = _ledger()
    entries = ledger["entries"]
    assert isinstance(entries, list)
    del entries[1]
    report = audit_forgetting(ledger)
    assert report["status"] == "VIOLATION"
    forgotten = next(row for row in report["violations"] if row["code"] == "SILENT_FORGETTING")
    assert forgotten["shot_id"] == "s3"
    assert forgotten["timestamp"] == "00:00:28"
    assert forgotten["track_id"] == "ada:badge"
    assert "s5" in forgotten["detail"]
    assert forgotten["formula"] == "silent_forgetting"


def test_missing_provenance_does_not_invent_forgetting() -> None:
    ledger = _ledger()
    entries = ledger["entries"]
    assert isinstance(entries, list)
    first = entries[0]
    assert isinstance(first, dict)
    first["provenance_ref"] = ""
    report = audit_forgetting(ledger)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "MISSING_PROVENANCE" for row in report["gaps"])
    assert not any(row["code"] == "SILENT_FORGETTING" for row in report["violations"])


def test_missing_interaction_reason_is_incomplete() -> None:
    ledger = _ledger()
    entries = ledger["entries"]
    assert isinstance(entries, list)
    first = entries[0]
    assert isinstance(first, dict)
    first["interaction_reason"] = " "
    report = audit_forgetting(ledger)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "MISSING_INTERACTION_REASON" for row in report["gaps"])


def test_inverted_time_span_is_incomplete() -> None:
    ledger = _ledger()
    entries = ledger["entries"]
    assert isinstance(entries, list)
    first = entries[0]
    assert isinstance(first, dict)
    span = first["time_span"]
    assert isinstance(span, dict)
    span["start"] = "00:00:40"
    span["end"] = "00:00:24"
    report = audit_forgetting(ledger)
    assert report["status"] == "INCOMPLETE"
    assert any(row["code"] == "TIME_SPAN_ORDER" for row in report["gaps"])


def test_release_closes_the_pressure_before_a_later_return() -> None:
    ledger = _ledger()
    appearances = ledger["appearances"]
    assert isinstance(appearances, list)
    appearances.append(
        {
            "scene_id": "scene-c",
            "shot_id": "s7",
            "timestamp": "00:02:00",
            "character_id": "ada",
        }
    )
    report = audit_forgetting(ledger)
    assert report["status"] == "CLEAR"
    assert report["violations"] == []


def test_same_scene_release_closes_the_pressure() -> None:
    ledger = _ledger()
    entries = ledger["entries"]
    assert isinstance(entries, list)
    first = entries[0]
    assert isinstance(first, dict)
    released = dict(first)
    released["shot_id"] = "s4"
    released["timestamp"] = "00:00:40"
    released["release"] = "the doorway closes on the transfer"
    released["provenance_ref"] = "ledger:scene-a:s4"
    del entries[1]
    entries.append(released)
    appearances = ledger["appearances"]
    assert isinstance(appearances, list)
    appearances.append(
        {
            "scene_id": "scene-c",
            "shot_id": "s7",
            "timestamp": "00:02:00",
            "character_id": "ada",
        }
    )
    report = audit_forgetting(ledger)
    assert report["status"] == "CLEAR"
    assert report["violations"] == []


def test_carried_pressure_is_still_open_after_the_carry() -> None:
    ledger = _ledger()
    entries = ledger["entries"]
    assert isinstance(entries, list)
    second = entries[1]
    assert isinstance(second, dict)
    second["release"] = ""
    appearances = ledger["appearances"]
    assert isinstance(appearances, list)
    appearances.append(
        {
            "scene_id": "scene-c",
            "shot_id": "s7",
            "timestamp": "00:02:00",
            "character_id": "ada",
        }
    )
    report = audit_forgetting(ledger)
    assert report["status"] == "VIOLATION"
    forgotten = next(row for row in report["violations"] if row["code"] == "SILENT_FORGETTING")
    assert "s7" in forgotten["detail"]


def test_character_who_does_not_return_is_not_charged() -> None:
    ledger = _ledger()
    entries = ledger["entries"]
    assert isinstance(entries, list)
    del entries[1]
    ledger["appearances"] = []
    report = audit_forgetting(ledger)
    assert report["status"] == "CLEAR"
    assert report["violations"] == []
