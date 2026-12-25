#!/usr/bin/env python3
"""Compare a library port with the Python original on the same function calls."""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))


def run(cmd, **kw):
    return subprocess.run(cmd, text=True, capture_output=True, **kw)


def check_value_coerce(bin_path: str) -> list[str]:
    from kubrick.runtime import value_coerce as vc

    cases = [
        ("as_float", {"value": "1.5"}, vc.as_float("1.5")),
        ("as_float", {"value": 2}, vc.as_float(2)),
        ("as_float", {"value": True}, vc.as_float(True)),
        ("as_float", {"value": "x"}, vc.as_float("x")),
        ("as_number", {"value": 3}, vc.as_number(3)),
        ("as_number", {"value": "3"}, vc.as_number("3")),
        ("is_blank", {"value": None}, vc.is_blank(None)),
        ("is_blank", {"value": " NONE "}, vc.is_blank(" NONE ")),
        ("is_blank", {"value": "ok"}, vc.is_blank("ok")),
        ("as_text", {"value": "  hi "}, vc.as_text("  hi ")),
        ("as_text", {"value": 1}, vc.as_text(1)),
        ("text_items", {"value": " a "}, vc.text_items(" a ")),
        ("text_items", {"value": [" a ", "", "b"]}, vc.text_items([" a ", "", "b"])),
        ("unique_casefolded", {"value": ["A", "a", "B", ""]}, vc.unique_casefolded(["A", "a", "B", ""])),
        ("as_list", {"value": [1, 2]}, vc.as_list([1, 2])),
        ("as_list", {"value": "ab"}, vc.as_list("ab")),
    ]
    errors = []
    for name, payload, expected in cases:
        proc = run([bin_path, "--call", name, "--json", json.dumps(payload)])
        got = json.loads(proc.stdout)
        if got != expected and not (isinstance(expected, float) and got == expected):
            # JSON turns None into null
            if expected is None and got is None:
                continue
            if expected is True and got is True:
                continue
            if expected is False and got is False:
                continue
            errors.append(f"{name} {payload}: py={expected!r} port={got!r}")
    # no-args
    py = run([sys.executable, str(ROOT / "scripts/value_coerce.py")])
    port = run([bin_path])
    if py.returncode != port.returncode or py.stdout != port.stdout or py.stderr != port.stderr:
        errors.append("no-args mismatch")
    return errors


def check_layer_leakage(bin_path: str) -> list[str]:
    from kubrick.gates.layer_leakage import leakage_findings

    cases = [
        {"layout_geometry": ["empty chair"], "semantics_function": ["empty chair"], "attributes_states": []},
        {"layout_geometry": ["repeated cells"], "semantics_function": ["repeated cells"], "attributes_states": ["Repeated   cells"]},
        {"layout_geometry": ["door"], "semantics_function": [], "attributes_states": []},
    ]
    errors = []
    for layers in cases:
        expected = leakage_findings(layers)
        proc = run([bin_path, "--json", json.dumps(layers)])
        got = json.loads(proc.stdout)
        if got != expected:
            errors.append(f"leakage {layers}: py={expected!r} port={got!r}")
    py = run([sys.executable, str(ROOT / "scripts/layer_leakage.py")])
    port = run([bin_path])
    if py.returncode != port.returncode or py.stdout != port.stdout:
        errors.append("no-args mismatch")
    return errors


def main() -> int:
    name = sys.argv[1]
    bin_path = sys.argv[2]
    if name == "value_coerce":
        errors = check_value_coerce(bin_path)
    elif name == "layer_leakage":
        errors = check_layer_leakage(bin_path)
    else:
        print("unknown", name)
        return 2
    if errors:
        print("\n".join(errors))
        return 1
    print(f"{name}: PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
