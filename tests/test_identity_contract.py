"""Document revision linkage and the two distinct serialization policies."""

import hashlib
from datetime import date

import pytest

from kubrick.plan import cinematic_project_state as state
from kubrick.plan import production_engine
from kubrick.runtime.runtime_identity import value_digest
from kubrick.surfaces import surface_common as surface


def test_legacy_revision_format():
    payload = {"z": date(2026, 12, 11), "a": "Bühne"}
    expected = hashlib.sha256('{"a":"Bühne","z":"2026-12-11"}'.encode()).hexdigest()
    assert production_engine._digest(payload) == expected
    assert state._digest(payload) == surface._digest(payload) == expected[:16]
    with pytest.raises(TypeError):
        value_digest(payload)


def test_design_revision_rules():
    assert surface._design_revision(None) is None
    assert surface._design_revision("Revision: `v4`") == "v4"
    assert surface._design_revision("a" * 2001) == "r-" + state._digest("a" * 2000)
