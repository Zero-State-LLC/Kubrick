"""Do not collapse permissive, strict and placeholder-aware parsing."""
import sys
from pathlib import Path
from types import MappingProxyType

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from kubrick.plan.brief_constraints import string_list
from kubrick.providers.video_prep_common import number
from kubrick.runtime import value_coerce as values


def test_numeric_input_contract():
    assert number is values.as_number
    assert number(True) is None
    assert number("2") is None
    assert values.as_float("2") == number(2) == 2.0


def test_text_policies():
    assert values.as_text(42) == ""
    assert values.as_text("  X ") == "X"
    assert values.text_items(" X ") == ["X"]
    assert values.text_items(b"X") == []
    raw = [None, " none ", " ", 2, "NOT_COMPUTABLE"]
    assert values.text_items(raw) == ["None", "none", "2", "NOT_COMPUTABLE"]
    assert string_list(raw) == ["2"]
    assert values.unique_casefolded(["Maß", "MASS", "", "a"]) == ["Maß", "a"]


def test_mapping_ownership():
    source = {1: "one"}
    proxy = MappingProxyType(source)
    assert values.as_mapping(proxy) is proxy
    assert values.string_keyed_dict(proxy) is None
    assert values.string_keyed_dict(source) == {"1": "one"}
