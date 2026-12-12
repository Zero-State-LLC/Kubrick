"""Blind-read, reducer, and CLI checks for the causal-chain gate."""
from __future__ import annotations

import inspect
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "src"))
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from test_causal_chain_gate import _beat, _chain, _codes  # noqa: E402

from kubrick.gates.causal_blind_reader import classify_causal_read  # noqa: E402
from kubrick.gates.causal_chain import evaluate, main  # noqa: E402
from kubrick.gates.causal_reducer import (  # noqa: E402
    ALLOWED,
    EVENTS,
    STATES,
    DisallowedTransition,
    reduce_causal,
)


def test_weak_causal_read_and_type_mismatch() -> None:
    weak = evaluate(_chain(
        _beat("b1"),
        _beat(
            "b2",
            transition_type="THEREFORE",
            causal_link="and then they leave the yard",
        ),
    ))
    label = evaluate(_chain(
        _beat("b1", text="A figure waits."),
        _beat(
            "b2",
            text="The yard is quiet.",
            transition_type="THEREFORE",
            causal_link="THEREFORE",
        ),
    ))
    crossed = evaluate(_chain(
        _beat("b1"),
        _beat(
            "b2",
            transition_type="THEREFORE",
            causal_link="the door shuts but the alarm sounds",
        ),
    ))
    assert weak["state"] == "REJECTED"
    assert _codes(weak) == ["WEAK_CAUSAL_READ"]
    assert weak["trace"][-2:] == ["BLIND_READ_CHECK", "REJECTED"]
    assert _codes(label) == ["WEAK_CAUSAL_READ"]
    assert _codes(crossed) == ["BLIND_TYPE_MISMATCH"]


def test_blind_reader_ignores_the_label_argument() -> None:
    assert "transition_type" not in inspect.signature(classify_causal_read).parameters
    assert classify_causal_read("", "", "THEREFORE") == "AND_THEN"
    assert classify_causal_read("", "", "She presses the button.") == "AND_THEN"
    assert classify_causal_read("", "", "She walks so far.") == "AND_THEN"
    assert classify_causal_read("", "", "She uses the key, so the door opens.") == "THEREFORE"
    assert classify_causal_read("", "", "The Maß breaks, SO she leaves.") == "THEREFORE"
    assert classify_causal_read("", "", "THEREFORE AND_THEN") == "AND_THEN"
    assert classify_causal_read("", "", "THEREFORE and then") == "AND_THEN"
    crossed = "the key works so the door opens, but the alarm sounds"
    assert classify_causal_read("", "", crossed) == "BUT"
    with pytest.raises(TypeError):
        classify_causal_read("", "", None)


def test_reducer_allows_the_table_and_rejects_the_rest() -> None:
    assert {state for state, _event in ALLOWED} | set(ALLOWED.values()) == set(STATES)
    terminals = {"PASSED", "REJECTED", "NOT_COMPUTABLE"}
    assert {state for state, _event in ALLOWED} == set(STATES) - terminals
    for state in STATES:
        for event in EVENTS:
            if (state, event) in ALLOWED:
                assert reduce_causal(state, event) == ALLOWED[(state, event)]
            else:
                with pytest.raises(DisallowedTransition):
                    reduce_causal(state, event)
    with pytest.raises(DisallowedTransition) as unknown:
        reduce_causal("UNVERIFIED", "NOPE")
    assert unknown.value.state == "UNVERIFIED"
    with pytest.raises(DisallowedTransition):
        reduce_causal(["UNVERIFIED"], "START")
    state = "UNVERIFIED"
    for event in ("START", "EDGES_CLEAR", "CADENCE_CLEAR", "GROUNDING_CLEAR", "BLIND_CLEAR"):
        state = reduce_causal(state, event)
    assert state == "PASSED"


def test_cli_exit_codes(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("KUBRICK_PROJECT_DIR", raising=False)
    plain = tmp_path / "plain.json"
    plain.write_text(json.dumps({"frames": [{"frame_id": "a"}]}), encoding="utf-8")
    out = tmp_path / "out.json"
    assert main(["--input", str(plain), "--output", str(out)]) == 0
    assert json.loads(out.read_text(encoding="utf-8"))["engaged"] is False
    gap = tmp_path / "gap.json"
    gap.write_text(json.dumps(_chain(
        _beat("b1"),
        _beat("b2", transition_type="AND_THEN", causal_link="later"),
    )), encoding="utf-8")
    assert main(["--input", str(gap)]) == 1
    bad = tmp_path / "bad.json"
    bad.write_text("{", encoding="utf-8")
    assert main(["--input", str(bad)]) == 4
    number = tmp_path / "number.json"
    number.write_text(
        '{"beats":[{"beat_id":"b1"},{"beat_id":"b2","transition_type":1,"causal_link":"x"}]}',
        encoding="utf-8",
    )
    assert main(["--input", str(number)]) == 4
