"""Run directly for production dependencies, including function-local imports."""

from __future__ import annotations

import ast
import json
from graphlib import TopologicalSorter
from importlib.util import resolve_name
from pathlib import Path

SOURCE = Path(__file__).resolve().parents[1] / "src"


def modules():
    return {
        ".".join(p.relative_to(SOURCE).with_suffix("").parts).removesuffix(".__init__"): p
        for p in (SOURCE / "kubrick").rglob("*.py")
    }


def dependencies(*, include_types=False):
    files = modules()
    edges = {}
    for name, path in sorted(files.items()):
        package = name if path.stem == "__init__" else name.rpartition(".")[0]
        imports = set()
        tree = ast.parse(path.read_bytes())
        for node in ast.walk(tree):
            if isinstance(node, ast.If) and not include_types:
                if isinstance(node.test, ast.Name) and node.test.id == "TYPE_CHECKING":
                    node.body.clear()  # Keep the runtime else branch.
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                imports.update(alias.name for alias in node.names)
            elif isinstance(node, ast.ImportFrom):
                base = resolve_name("." * node.level + (node.module or ""), package)
                imports.add(base)
                imports.update(f"{base}.{alias.name}" for alias in node.names)
        edges[name] = sorted(imports.intersection(files))
    return edges


def test_acyclic_runtime():
    graph = dependencies()
    assert "kubrick.plan.storyboard" in graph["kubrick.plan.shot_plan"]
    assert not graph["kubrick.runtime.value_coerce"]
    assert graph["kubrick.plan.storyboard"] == ["kubrick.runtime.value_coerce"]
    TopologicalSorter(graph).prepare()  # CycleError lists a path back to the caller.


def test_shared_readers_have_one_implementation():
    owners = {"kubrick.plan.storyboard", "kubrick.runtime.value_coerce"}
    bodies = {}
    for name, path in modules().items():
        for fn in ast.parse(path.read_bytes()).body:
            if not isinstance(fn, ast.FunctionDef):
                continue
            statements = fn.body[1:] if ast.get_docstring(fn) is not None else fn.body
            key = tuple(ast.dump(stmt) for stmt in statements)
            bodies.setdefault(key, []).append((name, fn.name))
    duplicates = [
        sites
        for sites in bodies.values()
        if len(sites) > 1 and any(name in owners for name, _ in sites)
    ]
    assert not duplicates


if __name__ == "__main__":
    print(json.dumps(dependencies(include_types=True), indent=2))
