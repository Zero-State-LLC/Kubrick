"""Stage and verify immutable, local-only compile and review checkpoints."""

from __future__ import annotations

import json
import os
import sys
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

from kubrick.paths import SKILL_ROOT
from kubrick.runtime.io_safety import load_structured, resolve_bounded_path, write_text_bounded
from kubrick.runtime.runtime_identity import file_digest, value_digest

RECORD = "kubrick-checkpoint.json"


class LockBusy(OSError):
    """Another local operation owns this destination."""


@contextmanager
def exclusive_file(path: Path, *, create: bool) -> Iterator[None]:
    """Release on descriptor close, even if an interrupted job leaves a lock file."""
    if path.is_symlink() or (path.exists() and path.stat().st_nlink != 1):
        raise ValueError("linked lock file")
    with path.open("a+b" if create else "r+b") as handle:
        handle.seek(0)
        try:
            if sys.platform == "win32":
                import msvcrt

                msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl

                fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            raise LockBusy("another Kubrick operation is running") from exc
        yield


def _inventory(root: Path, *, output: bool = False) -> str:
    """Hash regular files by relative name. Never follow an external media link."""
    if not root.is_dir():
        raise ValueError(f"missing checkpoint directory: {root}")
    records = []
    pending = [root]
    while pending:
        folder = pending.pop()
        for path in folder.iterdir():
            if path.is_symlink() or path.resolve() != path:
                raise ValueError(f"linked checkpoint path: {path}")
            if path.is_dir():
                if path.name == ".git":
                    raise ValueError("choose a dedicated input directory outside Git metadata")
                pending.append(path)
                continue
            if not path.is_file():
                raise ValueError(f"unsupported checkpoint path: {path}")
            if output and path == root / RECORD:
                continue
            records.append((path.relative_to(root).as_posix(), file_digest(path)))
    return value_digest(sorted(records))


def _tool_identity() -> str:
    from kubrick.runtime.runtime_identity import file_bundle_digest

    files = [SKILL_ROOT / "kubrick.manifest.yaml", SKILL_ROOT / "VERSION"]
    for name in ("src/kubrick", "scripts", "schemas", "references", "assets"):
        files.extend(
            p
            for p in (SKILL_ROOT / name).rglob("*")
            if "__pycache__" not in p.parts and p.is_file() and p.suffix != ".pyc"
        )
    return file_bundle_digest(SKILL_ROOT, files)


def checkpoint(
    stage: str,
    root: Path,
    out: Path,
    inputs: dict[str, Path | None],
    options: dict,
    produce: Callable[[Path], None],
) -> bool:
    """Return true on verified reuse. Only local deterministic producers are eligible."""
    source = resolve_bounded_path(root)
    if Path(out).is_symlink() or (Path(out).exists() and not Path(out).is_dir()):
        raise ValueError("linked checkpoint output")
    dest = resolve_bounded_path(out, for_write=True)
    if dest.is_relative_to(source) or source.is_relative_to(dest):
        raise ValueError("keep checkpoint output separate from the source directory")
    if stage not in {"compile", "review"}:
        raise ValueError("external attempts require manual reconciliation")
    main = "compile-receipt.json" if stage == "compile" else "review.json"
    paths = {}
    for key, raw in inputs.items():
        if raw is not None:
            path = resolve_bounded_path(raw)
            if not path.is_relative_to(source) or not path.is_file():
                raise ValueError(f"{key} must be a file in the checkpoint input directory")
            paths[key] = path.relative_to(source).as_posix()
    dest.parent.mkdir(parents=True, exist_ok=True)
    lock = dest.with_name(f".{dest.name}.kubrick-lock")
    with exclusive_file(lock, create=True):
        source_hash = _inventory(source)
        identity = value_digest(
            [stage, source_hash, paths, options, _tool_identity(), sys.version, sys.platform]
        )
        if dest.exists():
            record = dest / RECORD
            if not record.is_file() or record.is_symlink():
                raise ValueError("uncommitted output, preserve it and choose a fresh destination")
            receipt = load_structured(record)
            if receipt.get("version") != 1 or receipt.get("attempt") != "local-complete":
                raise ValueError("unknown attempt, reconcile it before continuing")
            if receipt.get("identity") != identity or receipt.get("stage") != stage:
                raise ValueError("checkpoint inputs changed, choose a fresh destination")
            if (
                receipt.get("outputs") != _inventory(dest, output=True)
                or not (dest / main).is_file()
            ):
                raise ValueError("damaged checkpoint, preserve it and choose a fresh destination")
            if _inventory(source) != source_hash:
                raise ValueError("inputs changed during checkpoint verification")
            return True
        with TemporaryDirectory(prefix=f".{dest.name}-", dir=dest.parent) as temp:
            staged = Path(temp).resolve() / "result"
            produce(staged)
            if _inventory(source) != source_hash:
                raise ValueError("inputs changed during production")
            outputs = _inventory(staged, output=True)
            result = load_structured(staged / main)
            if stage == "compile" and result.get("status") != "COMPILED":
                raise ValueError("incomplete compilation")
            if stage == "review" and result.get("authority") != "PROPOSED":
                raise ValueError("unexpected review authority")
            receipt = {
                "stage": stage,
                "identity": identity,
                "outputs": outputs,
                "attempt": "local-complete",
                "version": 1,
            }
            write_text_bounded(staged / RECORD, json.dumps(receipt, indent=2))
            os.rename(staged, dest)
    return False


def resume_compile(args, compile_stage):
    from argparse import Namespace

    if not args.root:
        raise ValueError("--resume requires a dedicated --root input directory")

    def produce(staged):
        compile_stage(Namespace(**{**vars(args), "out": staged}))

    checkpoint(
        "compile", args.root, Path(args.out),
        {k: getattr(args, k) for k in ("brief", "ledger", "storyboard_plan", "previous_review")},
        {"mode": args.mode, "provider": args.provider, "strict": args.strict}, produce,
    )
    receipt = resolve_bounded_path(args.out) / "compile-receipt.json"
    print(receipt.read_text(encoding="utf-8"))
