"""Serialization and timestamp behavior across command entry points."""
from datetime import datetime, timedelta
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from kubrick.adapters.build_model_adapter_packet import save
from kubrick.corpus import symbolic_ledger
from kubrick.plan import production_engine, propagate_graph_state
from kubrick.runtime import extract_forge_signals, graph_operators, structured_io


def test_yaml_destinations(tmp_path, capsys, monkeypatch):
    monkeypatch.setenv("KUBRICK_PROJECT_DIR", str(tmp_path))
    data = {"z": 2, "a": 1}
    target = tmp_path / "result.json"
    expected = "z: 2\na: 1\n"
    for writer in (save, propagate_graph_state.dump):
        writer(str(target), data)
        assert target.read_text() == expected
        assert capsys.readouterr().out == ""
    for emit in (graph_operators.dump, extract_forge_signals.dump):
        emit(data, target)
        assert target.read_text() == expected
        assert capsys.readouterr().out == expected + "\n"
    assert graph_operators.load is structured_io.load_mapping


def test_clock_preserves_utc_offset():
    for now in (production_engine._now, symbolic_ledger.now):
        assert datetime.fromisoformat(now()).utcoffset() == timedelta(0)
