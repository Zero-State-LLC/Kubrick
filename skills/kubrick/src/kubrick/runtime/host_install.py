"""Install one project-local Kubrick profile and manage its staged revisions."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import uuid
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

from kubrick.paths import SKILL_ROOT
from kubrick.runtime.host_install_payload import (
    InstallError,
    owned_path,
    payload_digest,
    revision_inventory,
)
from kubrick.runtime.host_profiles import HOST_PROFILES
from kubrick.runtime.project_context import resolve_project

_STORE = ".kubrick/host-install"
_OWNER = b"Kubrick portable host install v1\n"
_REVISION = re.compile(r"[a-f0-9]{32}")
_PYTHON_PROBE = """
import importlib.util, json, sys
modules = ("yaml", "jsonschema", "PIL", "numpy", "cv2", "opentimelineio")
print(json.dumps({"version": list(sys.version_info[:3]),
                  "executable": sys.executable, "isolated": sys.prefix != sys.base_prefix,
                  "optional_modules": {
                      name: importlib.util.find_spec(name) is not None for name in modules
                  }}))
"""


def _write(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(dir=path.parent, prefix=".kubrick-stage-")
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(name, path)
    finally:
        Path(name).unlink(missing_ok=True)


def _encode(record: dict[str, Any]) -> bytes:
    return (json.dumps(record, indent=2, sort_keys=True) + "\n").encode("utf-8")


def _read(path: Path) -> bytes | None:
    return path.read_bytes() if path.exists() else None


def _digest(data: bytes | None) -> str | None:
    return hashlib.sha256(data).hexdigest() if data is not None else None


@contextmanager
def _lock(store: Path, *, create: bool) -> Iterator[None]:
    if create:
        store.mkdir(parents=True, exist_ok=True)
    if not store.exists():
        yield
        return
    lock = owned_path(store, "lock")
    with lock.open("a+b" if create else "r+b") as handle:
        if sys.platform == "win32":
            import msvcrt

            handle.seek(0)
            try:
                msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
            except OSError as exc:
                raise InstallError("another Kubrick installation operation is running") from exc
        else:
            import fcntl

            try:
                fcntl.flock(handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as exc:
                raise InstallError("another Kubrick installation operation is running") from exc
        # Closing the descriptor releases the lock, including on interruption.
        yield


def _record(store: Path, name: str) -> dict[str, Any] | None:
    raw = _read(owned_path(store, name))
    if raw is None:
        return None
    record = json.loads(raw)
    if not isinstance(record, dict):
        raise InstallError(f"invalid installation record: {store / name}")
    return record


def _revision_path(store: Path, generation: str) -> Path:
    if not isinstance(generation, str) or not _REVISION.fullmatch(generation):
        raise InstallError("invalid installation generation")
    return owned_path(store, f"revisions/{generation}")


def _runtime(store: Path, activation: dict[str, Any]) -> tuple[Path, Path]:
    revision = _revision_path(store, activation["generation"])
    payload = owned_path(revision, "payload")
    value = activation["python"]
    python = Path(value) if Path(value).is_absolute() else owned_path(revision, value)
    return payload, python


def _profile_path(project: Path, host: str) -> Path:
    return owned_path(project, HOST_PROFILES[host].path)


def _validate_discovery_paths(project: Path, state: dict[str, Any] | None) -> None:
    active_host = state["host"] if state else None
    for host in HOST_PROFILES:
        path = _profile_path(project, host)
        if host != active_host and path.exists():
            raise InstallError(f"another Kubrick discovery file exists: {path}")
    if state:
        path = _profile_path(project, state["host"])
        if _digest(_read(path)) != state["profile_sha256"]:
            raise InstallError(f"Kubrick discovery file is missing or has edits: {path}")


def _finish(project: Path, store: Path, pending: dict[str, Any]) -> None:
    """Complete a persisted profile swap, accepting either side of an interrupted replace."""
    before, after = pending["before"], pending["after"]
    old_host = before["host"] if before else None
    host = (after or before)["host"]
    profile = _profile_path(project, host)
    existing = _digest(_read(profile))
    old_digest = before["profile_sha256"] if before else None
    new_digest = after["profile_sha256"] if after else None
    switching = old_host is not None and old_host != host
    if existing not in {None if switching else old_digest, new_digest}:
        raise InstallError(f"Kubrick discovery file changed during installation: {profile}")
    data = pending["profile"].encode("utf-8") if after else None
    if _digest(data) != new_digest:
        raise InstallError("pending profile failed its checksum")
    if switching and old_host is not None:
        old_profile = _profile_path(project, old_host)
        observed = _digest(_read(old_profile))
        if observed not in {None, old_digest}:
            raise InstallError(f"Kubrick discovery file changed during installation: {old_profile}")
        rollback_data = pending["old_profile"].encode("utf-8")
        if _digest(rollback_data) != old_digest:
            raise InstallError("pending previous profile failed its checksum")
        # Remove the old discoverable file before exposing the new one.
        old_profile.unlink(missing_ok=True)
        if existing != new_digest and data is not None:
            try:
                _write(profile, data)
            except OSError:
                _write(old_profile, rollback_data)
                raise
            existing = new_digest
    if existing != new_digest:
        if data is not None:
            _write(profile, data)
        else:
            profile.unlink()
    state_file = owned_path(store, "active.json")
    if after:
        _write(state_file, _encode(after))
    else:
        state_file.unlink(missing_ok=True)
    for generation in pending["remove"]:
        path = _revision_path(store, generation)
        if path.exists():
            previous = before.get("previous") or {}
            retired = before if generation == before["generation"] else previous
            expected = retired.get("inventory_sha256")
            try:
                pristine = expected and expected == revision_inventory(path)
            except (OSError, InstallError):
                pristine = False
            if pristine:
                shutil.rmtree(path)
            else:
                print(f"Retained unverified or locally modified Kubrick revision: {path}",
                      file=sys.stderr)
    owned_path(store, "pending.json").unlink()


def _activate(
    project: Path,
    store: Path,
    before: dict[str, Any] | None,
    after: dict[str, Any] | None,
    profile: str = "",
    *,
    operation: str,
) -> None:
    before_generations = _retained_generations(before)
    after_generations = _retained_generations(after)
    pending = {
        "before": before, "after": after, "profile": profile,
        "remove": sorted(before_generations - after_generations),
        "operation": operation,
    }
    if before and after and before["host"] != after["host"]:
        old_profile = _read(_profile_path(project, before["host"]))
        if old_profile is None or _digest(old_profile) != before["profile_sha256"]:
            raise InstallError("previous profile changed before activation")
        pending["old_profile"] = old_profile.decode("utf-8")
    _write(owned_path(store, "pending.json"), _encode(pending))
    _finish(project, store, pending)


def _retained_generations(state: dict[str, Any] | None) -> set[str]:
    if not state:
        return set()
    previous = state.get("previous")
    return {state["generation"], previous["generation"]} if previous else {state["generation"]}


def _probe(python: Path) -> dict[str, Any]:
    check = subprocess.run(
        [str(python), "-I", "-c", _PYTHON_PROBE],
        capture_output=True, check=True, text=True, timeout=30,
    )
    data = json.loads(check.stdout)
    if tuple(data["version"][:2]) < (3, 10):
        raise InstallError("Kubrick requires Python 3.10 or newer")
    return data


def _validation_ready(info: dict[str, Any]) -> bool:
    return all(info["optional_modules"][name] for name in ("yaml", "jsonschema"))


def _stage(
    project: Path, store: Path, source: Path, host: str, python: Path, isolated: bool,
    wheelhouse: Path | None,
) -> dict[str, Any]:
    generation = uuid.uuid4().hex
    revision = _revision_path(store, generation)
    info = _probe(python)
    # Record the new directory before filling it so an interrupted build is reclaimable.
    _write(owned_path(store, "staging.json"), _encode({"generation": generation}))
    revision.mkdir(parents=True)
    payload = revision / "payload"
    digest = payload_digest(source, payload)
    executable = python
    if isolated:
        subprocess.run(
            [str(python), "-I", "-m", "venv", "--copies", str(revision / "venv")],
            capture_output=True, text=True, check=True, timeout=120,
        )
        relative_python = "venv/Scripts/python.exe" if os.name == "nt" else "venv/bin/python"
        executable = revision / relative_python
        if wheelhouse:
            subprocess.run(
                [
                    str(executable), "-I", "-m", "pip", "--isolated", "install", "--no-index",
                    "--only-binary=:all:", "--find-links", str(wheelhouse),
                    "-r", str(payload / "requirements.txt"),
                ],
                capture_output=True, text=True, check=True, timeout=120,
            )
        info = _probe(executable)
    validation = "smoke" if _validation_ready(info) else "manifest"
    subprocess.run(
        [
            str(executable), "-I", "-B", str(payload / "scripts/kubrick.py"), "--project",
            str(project), "do", "check", "--action", validation,
        ],
        cwd=project, capture_output=True, text=True, check=True, timeout=60,
    )
    python_value = executable.relative_to(revision).as_posix() if isolated else str(executable)
    return {
        "host": host,
        "generation": generation,
        "revision_sha256": digest,
        "inventory_sha256": revision_inventory(revision),
        "version": (payload / "VERSION").read_text(encoding="utf-8").strip(),
        "python": python_value,
        "base_python": str(python),
        "isolated": isolated,
        "wheelhouse": str(wheelhouse) if wheelhouse else None,
    }


def _clear_stage(store: Path, state: dict[str, Any] | None) -> None:
    stage = _record(store, "staging.json")
    if stage is None:
        return
    generation = stage["generation"]
    if generation not in _retained_generations(state):
        path = _revision_path(store, generation)
        if path.exists():
            shutil.rmtree(path)
    owned_path(store, "staging.json").unlink()


def _doctor(project: Path, store: Path, state: dict[str, Any]) -> dict[str, Any]:
    payload, python = _runtime(store, state)
    profile = _profile_path(project, state["host"])
    info = _probe(python)
    if not (payload / "scripts/kubrick.py").is_file():
        raise InstallError(f"installed runtime entry point is missing: {payload}")
    if payload_digest(payload) != state["revision_sha256"]:
        raise InstallError(f"installed runtime failed its checksum: {payload}")
    validation_ready = _validation_ready(info)
    return {
        "status": "OK" if validation_ready else "READY_STDLIB",
        "host": state["host"],
        "discovery": HOST_PROFILES[state["host"]].discovery,
        "project": str(project),
        "profile": str(profile),
        "payload": str(payload),
        "revision_sha256": state["revision_sha256"],
        "version": state["version"],
        "project_venv": state["isolated"],
        "interpreter": info,
        "validation_dependencies_ready": validation_ready,
        "validation_remedy": (
            None if validation_ready else
            "Use update --python with PyYAML and jsonschema installed, "
            "or update --venv --wheelhouse with their wheels and dependencies."
        ),
        "ffmpeg": shutil.which("ffmpeg"),
        "ffprobe": shutil.which("ffprobe"),
        "mcp_command": [
            str(python), "-B", str(payload / "scripts/mcp_kubrick_server.py"),
            "--project", str(project),
        ],
        "cli_command": [
            str(python), "-B", str(payload / "scripts/kubrick.py"), "--project", str(project),
        ],
    }


def _prepare_profile(
    project: Path, store: Path, state: dict[str, Any], previous: dict[str, Any] | None,
) -> tuple[dict[str, Any], str]:
    payload, python = _runtime(store, state)
    profile = HOST_PROFILES[state["host"]].render(project, payload, python)
    retained = {key: value for key, value in (previous or {}).items() if key != "previous"}
    updated = {
        **state,
        "profile_sha256": _digest(profile.encode("utf-8")),
        "previous": retained or None,
    }
    return updated, profile


def _operate(
    args: argparse.Namespace, project: Path, store: Path, state: dict[str, Any] | None,
) -> dict[str, Any]:
    host = args.host or (state["host"] if state else None)
    if host is None:
        raise InstallError("--host is required for a new installation")
    if state and host != state["host"] and args.command not in {"preview", "update"}:
        raise InstallError(f"this project already uses the {state['host']} profile")
    command = args.command
    if command == "preview":
        return {
            "status": "PREVIEW", "host": host, "project": str(project),
            "profile": str(_profile_path(project, host)), "store": str(store),
            "discovery": HOST_PROFILES[host].discovery,
            "operation": "update" if state else "install",
            "version": (SKILL_ROOT / "VERSION").read_text(encoding="utf-8").strip(),
            "python": args.python or (state["base_python"] if state else sys.executable),
            "project_venv": args.venv or bool(not args.python and state and state["isolated"]),
            "wheelhouse": args.wheelhouse,
        }
    if state is None and command != "install":
        raise InstallError("no portable Kubrick installation exists in this project")
    if command == "doctor":
        assert state is not None
        return _doctor(project, store, state)
    if command == "uninstall":
        _activate(project, store, state, None, operation=command)
        return {"status": "UNINSTALLED", "host": host, "project": str(project)}
    if command == "rollback":
        assert state is not None
        if not state["previous"]:
            raise InstallError("no previous Kubrick revision is available")
        _doctor(project, store, state["previous"])
        after, profile = _prepare_profile(project, store, state["previous"], None)
    else:
        if command == "install" and state:
            if args.python or args.venv:
                raise InstallError("use update to change an installed interpreter")
            return _doctor(project, store, state)
        isolated = args.venv or bool(not args.python and state and state["isolated"])
        base_python = args.python or (state["base_python"] if state else sys.executable)
        python = Path(os.path.abspath(Path(base_python).expanduser()))
        wheelhouse = args.wheelhouse or (
            state.get("wheelhouse") if state and isolated else None
        )
        wheels = resolve_project(wheelhouse) if wheelhouse else None
        next_state = _stage(project, store, SKILL_ROOT, host, python, isolated, wheels)
        if state and all(
            state[key] == next_state[key]
            for key in ("host", "revision_sha256", "isolated", "base_python", "wheelhouse")
        ):
            try:
                unchanged = _doctor(project, store, state)
            except (OSError, InstallError, subprocess.SubprocessError):
                # A matching staged revision also serves as a repair for corrupt files.
                pass
            else:
                _clear_stage(store, state)
                return unchanged
        after, profile = _prepare_profile(project, store, next_state, state)
    _activate(project, store, state, after, profile, operation=command)
    _clear_stage(store, after)
    return _doctor(project, store, after)


def run(args: argparse.Namespace) -> dict[str, Any]:
    project = resolve_project(args.project)
    store = owned_path(project, _STORE)
    marker = owned_path(store, "owner")
    read_only = args.command in {"preview", "doctor"}
    create = args.command == "install" and not marker.exists()
    if store.exists() and not marker.exists() and any(
        item.name != "lock" for item in store.iterdir()
    ):
        raise InstallError(f"unmanaged installation directory: {store}")
    with _lock(store, create=create):
        owner = _read(marker)
        if owner is None and create:
            _write(marker, _OWNER)
        elif owner != _OWNER and (owner is not None or not read_only):
            raise InstallError(f"no managed installation directory: {store}")
        pending = _record(store, "pending.json")
        if pending:
            if read_only:
                raise InstallError(
                    "installation was interrupted; rerun a modifying operation to recover"
                )
            _finish(project, store, pending)
        state = _record(store, "active.json")
        if not read_only:
            _clear_stage(store, state)
        _validate_discovery_paths(project, state)
        if pending and args.command == pending.get("operation"):
            installed = pending["after"]
            recovered_host = (installed or pending["before"])["host"]
            same_host = args.host is None or args.host == recovered_host
            if same_host and not (args.python or args.venv):
                if installed:
                    return _doctor(project, store, installed)
                return {"status": "UNINSTALLED", "host": recovered_host, "project": str(project)}
        return _operate(args, project, store, state)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument(
        "command", choices=("preview", "install", "update", "rollback", "uninstall", "doctor"),
    )
    parser.add_argument("--project", required=True)
    parser.add_argument("--host", choices=sorted(HOST_PROFILES))
    interpreter = parser.add_mutually_exclusive_group()
    interpreter.add_argument("--python", help="path to the interpreter to use")
    interpreter.add_argument(
        "--venv", action="store_true", help="create an offline project virtual environment",
    )
    parser.add_argument("--wheelhouse", help="install validation wheels offline with --venv")
    args = parser.parse_args(argv)
    if (args.python or args.venv) and args.command not in {"preview", "install", "update"}:
        parser.error("--python and --venv apply to preview, install, or update")
    if args.wheelhouse and not args.venv:
        parser.error("--wheelhouse requires --venv")
    try:
        print(json.dumps(run(args), indent=2))
    except subprocess.CalledProcessError as exc:
        detail = (exc.stderr or exc.stdout or "").strip()
        print(f"Kubrick runtime validation failed: {detail}", file=sys.stderr)
        return 2
    except (
        OSError, RuntimeError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired,
    ) as exc:
        print(f"Kubrick installation: {exc}", file=sys.stderr)
        return 2
    return 0
