"""Import boundaries, including imports inside functions. Run directly for the graph."""
from __future__ import annotations

import ast
import json
from importlib.util import resolve_name
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def dependencies() -> dict[str, list[str]]:
    files = {
        ".".join(p.relative_to(ROOT / "src").with_suffix("").parts).removesuffix(".__init__"): p
        for p in (ROOT / "src/kubrick").rglob("*.py")
    }
    edges = {}
    for name, path in sorted(files.items()):
        package = name if path.stem == "__init__" else name.rpartition(".")[0]
        imports = set()
        for node in ast.walk(ast.parse(path.read_bytes())):
            if isinstance(node, ast.Import):
                imports.update(alias.name for alias in node.names)
            elif isinstance(node, ast.ImportFrom):
                base = resolve_name("." * node.level + (node.module or ""), package)
                imports.add(base)
                imports.update(f"{base}.{alias.name}" for alias in node.names)
        edges[name] = sorted(imports.intersection(files))
    return edges


if __name__ == "__main__":
    print(json.dumps(dependencies(), indent=2))
