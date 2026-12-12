#!/usr/bin/env python3
"""Deterministic runtime identities for Kubrick receipts.

All hashes use canonical relative paths and file bytes. Absolute checkout paths,
file metadata, timestamps, and environment details are excluded.
"""
from __future__ import annotations

import hashlib
import json
import re
from pathlib import Path
from typing import Any, Iterable

from kubrick.paths import SKILL_ROOT, implementation_of

ROOT = SKILL_ROOT


REVISION_RE = re.compile(r"Revision:\s*`([^`]+)`")


def artifact_digest(payload: Any) -> str:
    """Artifact inputs allow string fallbacks. Evidence digests require JSON values."""
    canonical = json.dumps(
        payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False, default=str,
    )
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()


def revision_digest(payload: Any) -> str:
    """Short project and surface identifiers retain the original 16 hex digits."""
    return artifact_digest(payload)[:16]


def revision_from_text(text: str | None, prefix: str = "r") -> str | None:
    if not text:
        return None
    match = REVISION_RE.search(text)
    if match:
        return match.group(1)
    return f"{prefix}-{revision_digest(text[:2000])}"


def canonical_json(value: Any) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def value_digest(value: Any) -> str:
    return hashlib.sha256(canonical_json(value).encode("utf-8")).hexdigest()


def file_bundle_digest(root: Path, paths: Iterable[Path]) -> str:
    digest = hashlib.sha256()
    normalized = sorted({path.resolve() for path in paths if path.is_file()})
    for path in normalized:
        relative = path.relative_to(root.resolve()).as_posix()
        digest.update(relative.encode("utf-8"))
        digest.update(b"\0")
        digest.update(path.read_bytes())
        digest.update(b"\0")
    return digest.hexdigest()


def _manifest(root: Path) -> dict[str, Any]:
    return json.loads((root / "kubrick.manifest.yaml").read_text(encoding="utf-8"))


def _yaml_scalar(path: Path, key: str) -> str:
    pattern = re.compile(rf"^{re.escape(key)}:\s*([^#\s]+)", re.MULTILINE)
    match = pattern.search(path.read_text(encoding="utf-8"))
    return match.group(1) if match else "unknown"


def corpus_files(root: Path = ROOT) -> list[Path]:
    references = root / "references"
    files = [
        references / "corpus-index.yaml",
        references / "executable-corpus-registry.yaml",
        references / "symbolic-narrative-patterns.yaml",
        references / "narrative-affordance-registry.md",
        references / "transformation-grammar-registry.md",
    ]
    for directory in ("patterns", "pattern-manifests", "corpus"):
        base = references / directory
        if base.is_dir():
            files.extend(path for path in base.rglob("*") if path.is_file())
    return files


def corpus_identity(root: Path = ROOT) -> tuple[str, str]:
    index = root / "references/corpus-index.yaml"
    version = _yaml_scalar(index, "index_version")
    return version, file_bundle_digest(root, corpus_files(root))


def schema_bundle_identity(root: Path = ROOT) -> str:
    manifest = _manifest(root)
    paths = [root / relative for relative in manifest["schemas"]]
    return f"sha256:{file_bundle_digest(root, paths)}"


def provider_adapter_identity(provider: str, root: Path = ROOT) -> str:
    if provider == "none":
        return "none"
    names = {
        "generic": ["adapt_provider.py"],
        "grok-imagine": ["adapt_provider.py", "adapt_grok_imagine.py"],
        "flux": ["adapt_provider.py"],
        "sd3": ["adapt_provider.py"],
        "midjourney": ["adapt_provider.py"],
        "keyframe": ["adapt_provider.py", "adapt_keyframe.py"],
        "comfyui": ["adapt_provider.py"],
    }
    comfyui_modules = (
        "src/kubrick/adapters/comfyui_workflow.py",
        "src/kubrick/providers/comfyui_job.py",
        "src/kubrick/providers/comfyui_preflight.py",
    )
    chosen = ["build_model_adapter_packet.py", *names.get(provider, [])]
    paths = [implementation_of(root / "scripts" / name) for name in chosen]
    if provider == "comfyui":
        paths.extend(root / relative for relative in comfyui_modules)
    return f"sha256:{file_bundle_digest(root, paths)}"


def compile_identity(
    normalized_input: dict[str, Any],
    *,
    mode: str,
    provider: str,
    root: Path = ROOT,
) -> dict[str, Any]:
    manifest = _manifest(root)
    corpus_version, corpus_digest = corpus_identity(root)
    options = {"mode": mode, "provider": provider}
    return {
        "kubrick_version": manifest["version"],
        "corpus_version": corpus_version,
        "corpus_digest": f"sha256:{corpus_digest}",
        "schema_bundle_version": schema_bundle_identity(root),
        "provider_adapter_version": provider_adapter_identity(provider, root),
        "command": "compile",
        "normalized_options": options,
        "normalized_input_digest": f"sha256:{value_digest(normalized_input)}",
        "command_digest": f"sha256:{value_digest({'command': 'compile', 'options': options})}",
    }
