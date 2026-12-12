"""Lock evaluation must not suppress evidence for another request."""

from concurrent.futures import ThreadPoolExecutor
from threading import Event

from kubrick.plan.lock_carriers import negative_only_warnings
from kubrick.plan.lock_prompt_text import compiled_prompt_text
from kubrick.prompts import storyboard_prompts


def test_overlapping_compilations_are_independent(monkeypatch):
    entered, release = Event(), Event()

    def render(document):
        if document["name"] == "first":
            entered.set()
            assert release.wait(10)
        return [{"shot_id": "s", "prompt": document["name"]}]

    monkeypatch.setattr(storyboard_prompts, "shots_from_document", render)
    with ThreadPoolExecutor(max_workers=1) as pool:
        first = pool.submit(compiled_prompt_text, {"locks": [], "name": "first"})
        try:
            assert entered.wait(10)
            assert compiled_prompt_text({"locks": [], "name": "second"}) == {"s": "second"}
        finally:
            release.set()
        assert first.result() == {"s": "first"}


def test_negative_warnings_do_not_compile_prompts(monkeypatch):
    def unexpected(document):
        raise AssertionError("warning evaluation re-entered the compiler")

    monkeypatch.setattr(storyboard_prompts, "shots_from_document", unexpected)
    frame = {"frame_id": "s"}
    lock = {"id": "lamp", "kind": "light", "negative": "no red", "critical": True}
    doc = {"frames": [frame], "locks": [lock]}
    warnings = negative_only_warnings(doc, [frame], "generic")
    assert [w["code"] for w in warnings] == ["NEGATIVE_ONLY_LOCK"]
