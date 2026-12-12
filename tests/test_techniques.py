"""A match operation sees one consistent technique library."""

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
