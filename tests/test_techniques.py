"""A match operation sees one consistent technique library."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from kubrick.plan import shot_plan


def test_library_is_per_call(monkeypatch):
    loads = []

    def read():
        loads.append(1)
        return {"techniques": []}

    monkeypatch.setattr(shot_plan, "load_techniques", read)
    assert shot_plan.match_techniques([], "generic") == []
    assert not loads
    for _ in range(2):
        assert shot_plan.match_techniques([{}, {}, {}], "generic") == []
    assert len(loads) == 2
