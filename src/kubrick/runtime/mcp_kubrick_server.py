#!/usr/bin/env python3
"""Optional stdio MCP-like operator surface over the Kubrick CLI.

Does not become authoritative. Weak evidence fails closed. Requires no extra
dependencies beyond the skill's declared Python stack.

Primary tool: kubrick_do → python scripts/kubrick.py do <intent> …

Protocol: newline-delimited JSON-RPC 2.0 messages on stdin/stdout.
Methods: initialize, tools/list, tools/call, ping.

Security: intents/actions are allowlisted from the canonical manifest; args are
flag-validated and path-containing values are bounded to the project/skill roots.
Requests are byte-capped (KUBRICK_MCP_MAX_BYTES), calls are time-bounded
(KUBRICK_MCP_TIMEOUT), and missing runtime dependencies block spawning.
"""
from __future__ import annotations

import argparse
import json
import math
import os
import subprocess
import sys

from kubrick.paths import SKILL_ROOT

ROOT = SKILL_ROOT
PY = sys.executable

import kubrick.runtime.runtime_deps as runtime_deps  # noqa: E402
from kubrick.runtime import caller_paths, intent_router  # noqa: E402
from kubrick.runtime.io_safety import project_root  # noqa: E402
from kubrick.runtime.manifest_contract import load_manifest  # noqa: E402
from kubrick.runtime.mcp_operations import available_operations, validate_tokens  # noqa: E402
from kubrick.runtime.project_context import select_project  # noqa: E402

JsonDict = dict[str, object]

MANIFEST = load_manifest()
VERSION = str(MANIFEST.get("version", "0.15.0"))
_PROVIDER_LIST = ", ".join(str(name) for name in MANIFEST.get("providers", []))
OPERATIONS = available_operations(MANIFEST["intents"])
MCP_INTENTS = sorted({intent for intent, _ in OPERATIONS})

DEFAULT_MAX_BYTES = 1_048_576
DEFAULT_TIMEOUT_S = 120.0
_DRAIN_CHUNK = 65_536

TOOLS = [
    {
        "name": "kubrick_do",
        "description": (
            "Run a local Kubrick operation. Provider adapters: "
            f"{_PROVIDER_LIST}. The keyframe adapter emits a create_movie payload. "
            "Paths in args must stay inside the active project."
        ),
        "inputSchema": {
            "type": "object",
            "required": ["intent"],
            "properties": {
                "intent": {
                    "type": "string",
                    "enum": MCP_INTENTS,
                },
                "action": {"type": "string"},
                "args": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": (
                        "CLI flags after intent/action, e.g. "
                        '["--provider","keyframe","--packet","p.yaml"]'
                    ),
                },
            },
            "oneOf": [
                {
                    "properties": {
                        "intent": {"const": intent},
                        "action": {"enum": sorted(
                            action for route, action in OPERATIONS if route == intent
                        )},
                    },
                }
                for intent in MCP_INTENTS
            ],
        },
    }
]


def max_request_bytes() -> int:
    try:
        value = int(os.environ.get("KUBRICK_MCP_MAX_BYTES", ""))
    except ValueError:
        return DEFAULT_MAX_BYTES
    return value if value > 0 else DEFAULT_MAX_BYTES


def call_timeout_s() -> float:
    try:
        value = float(os.environ.get("KUBRICK_MCP_TIMEOUT", ""))
    except ValueError:
        return DEFAULT_TIMEOUT_S
    return value if math.isfinite(value) and value > 0 else DEFAULT_TIMEOUT_S


MAX_REQUEST_BYTES = max_request_bytes()
CALL_TIMEOUT_S = call_timeout_s()


def respond(msg_id: object, result: object = None, error: JsonDict | None = None) -> None:
    payload: JsonDict = {"jsonrpc": "2.0", "id": msg_id}
    if error is not None:
        payload["error"] = error
    else:
        payload["result"] = result
    sys.stdout.write(json.dumps(payload) + "\n")
    sys.stdout.flush()


def _error_result(text: str, structured: JsonDict | None = None) -> JsonDict:
    result: JsonDict = {"isError": True, "content": [{"type": "text", "text": text}]}
    if structured is not None:
        result["structuredContent"] = structured
    return result


def _policy_error(exc: object) -> JsonDict:
    return _error_result(
        f"MCP arg policy rejection: {exc}",
        {
            "status": "INVALID_COMMAND",
            "exit_code": 2,
            "fail_closed": True,
            "code": "MCP_ARG_POLICY",
        },
    )


def _deps_error(intent: str, action: str) -> JsonDict | None:
    needed = runtime_deps.action_requirements(MANIFEST, intent, action)
    missing = runtime_deps.missing_modules(needed)
    if not missing:
        return None
    return _error_result(
        f"missing runtime dependencies for {intent}.{action}: {', '.join(missing)}",
        {
            "status": "DEPENDENCY_UNAVAILABLE",
            "code": "DEPENDENCY_MISSING",
            "exit_code": 4,
            "fail_closed": True,
            "missing": list(missing),
        },
    )


def _run_cli(cli: list[str]) -> JsonDict:
    timeout = call_timeout_s()
    project = project_root()
    env = dict(os.environ)
    if sys.dont_write_bytecode:
        env["PYTHONDONTWRITEBYTECODE"] = "1"
    env.pop("KUBRICK_TELEMETRY_TOKEN", None)
    env["CI"] = "1"
    env["KUBRICK_MCP_DISPATCH"] = "1"
    try:
        proc = subprocess.run(
            [PY, str(ROOT / "scripts/kubrick.py"), "--project", str(project), *cli],
            cwd=project,
            env=env,
            stdin=subprocess.DEVNULL,
            text=True,
            capture_output=True,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        return _error_result(
            f"tool call exceeded {timeout}s",
            {
                "status": "NOT_COMPUTABLE",
                "code": "MCP_TIMEOUT",
                "exit_code": 1,
                "fail_closed": True,
                "timeout_s": timeout,
            },
        )
    text = (proc.stdout or "") + (("\n" + proc.stderr) if proc.stderr else "")
    if proc.returncode != 0:
        return _error_result(
            text.strip() or f"tool failed with code {proc.returncode}",
            {"status": "NOT_COMPUTABLE", "exit_code": proc.returncode, "fail_closed": True},
        )
    return {
        "isError": False,
        "content": [{"type": "text", "text": text.strip()}],
        "structuredContent": {"status": "OK", "exit_code": 0, "fail_closed": True},
    }


def call_tool(name: str, arguments: JsonDict) -> JsonDict:
    if name != "kubrick_do":
        return _error_result(f"unknown tool {name}")
    arguments = arguments or {}
    raw_intent = arguments.get("intent")
    if not raw_intent:
        return _error_result(
            "kubrick_do requires 'intent' (e.g. adapt, visual, check)",
            {"status": "NOT_COMPUTABLE", "exit_code": 2, "fail_closed": True},
        )
    intent = str(raw_intent)
    if intent not in MCP_INTENTS:
        return _policy_error(f"intent {intent!r} is not exposed over MCP")
    raw_action = arguments.get("action")
    try:
        root = project_root()
        args = caller_paths.rewrite(validate_tokens(arguments.get("args")), str(root), project=root)
        cli = ["do", intent, *(["--action", str(raw_action)] if raw_action else []), *args]
        route = intent_router.resolve(cli)
    except intent_router.RouterError as exc:
        if exc.message.startswith(("missing --action", "missing subcommand")):
            return _error_result(
                exc.message, {
                    "status": "INVALID_COMMAND", "code": "MCP_ACTION_REQUIRED",
                    "exit_code": 2, "fail_closed": True,
                },
            )
        return _policy_error(exc)
    except (OSError, RuntimeError, ValueError) as exc:
        return _policy_error(exc)
    if (intent, route.action) not in OPERATIONS or not route.script.is_file():
        return _policy_error(f"operation {intent}.{route.action} is not exposed over MCP")
    deps_problem = _deps_error(intent, route.action)
    if deps_problem is not None:
        return deps_problem
    return _run_cli(cli)


def _request_error(message: object) -> JsonDict | None:
    if not isinstance(message, dict):
        return {"code": -32600, "message": "invalid request"}
    if message.get("jsonrpc") != "2.0":
        return {"code": -32600, "message": "invalid request"}
    method = message.get("method")
    if not isinstance(method, str) or not method:
        return {"code": -32600, "message": "invalid request"}
    return None


def _params_error(message: JsonDict) -> JsonDict | None:
    raw = message.get("params")
    if "params" in message and raw is not None and not isinstance(raw, dict):
        return {"code": -32602, "message": "invalid params"}
    if message.get("method") != "tools/call":
        return None
    params = raw if isinstance(raw, dict) else {}
    if not isinstance(params.get("name"), str):
        return {"code": -32602, "message": "invalid params"}
    arguments = params.get("arguments")
    if "arguments" in params and arguments is not None and not isinstance(arguments, dict):
        return {"code": -32602, "message": "invalid params"}
    return None


def _initialize_result() -> JsonDict:
    return {
        "protocolVersion": "2024-11-05",
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "kubrick-operators", "version": VERSION},
        "instructions": (
            "Optional Kubrick operator surface. "
            "Use kubrick_do with intent and optional action/args. "
            "CLI remains authoritative for local work. "
            "Forge remains canonical for committed project state. "
            "Fail closed on weak evidence. "
            "Path args must remain inside the active project."
        ),
    }


def _tools_list() -> JsonDict:
    return {
        "tools": [
            {
                "name": t["name"],
                "description": t["description"],
                "inputSchema": t["inputSchema"],
            }
            for t in TOOLS
        ]
    }


def handle(message: JsonDict) -> None:
    method = message.get("method")
    msg_id = message.get("id")
    raw_params = message.get("params")
    params = raw_params if isinstance(raw_params, dict) else {}

    if method == "initialize":
        respond(msg_id, _initialize_result())
    elif method == "notifications/initialized":
        return
    elif method == "ping":
        respond(msg_id, {})
    elif method == "tools/list":
        respond(msg_id, _tools_list())
    elif method == "tools/call":
        arguments = params.get("arguments")
        if not isinstance(arguments, dict):
            arguments = {}
        respond(msg_id, call_tool(str(params.get("name")), arguments))
    elif msg_id is not None:
        respond(msg_id, error={"code": -32601, "message": f"Method not found: {method}"})


def dispatch(message: object) -> None:
    problem = _request_error(message)
    if problem is not None:
        msg_id = message.get("id") if isinstance(message, dict) and "id" in message else None
        respond(msg_id, error=problem)
        return
    if not isinstance(message, dict):
        respond(None, error={"code": -32600, "message": "invalid request"})
        return
    params_problem = _params_error(message)
    if params_problem is not None:
        respond(message.get("id"), error=params_problem)
        return
    handle(message)


def _drain_line() -> None:
    while True:
        chunk = sys.stdin.buffer.readline(_DRAIN_CHUNK)
        if not chunk or chunk.endswith(b"\n"):
            return


def _process_line(text: str) -> None:
    try:
        message = json.loads(text)
    except json.JSONDecodeError:
        respond(None, error={"code": -32700, "message": "parse error"})
        return
    try:
        dispatch(message)
    except Exception as exc:
        msg_id = message.get("id") if isinstance(message, dict) else None
        respond(msg_id, error={"code": -32603, "message": f"internal error: {exc}"})


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(
        usage="%(prog)s [--project DIRECTORY]", allow_abbrev=False,
    )
    try:
        remaining = select_project(sys.argv[1:] if argv is None else argv, pin_default=True)
    except (OSError, RuntimeError, ValueError) as exc:
        parser.error(str(exc))
    parser.parse_args(remaining)
    while True:
        cap = max_request_bytes()
        raw = sys.stdin.buffer.readline(cap + 1)
        if raw == b"":
            return
        if len(raw) > cap:
            if not raw.endswith(b"\n"):
                _drain_line()
            respond(None, error={"code": -32600, "message": f"request exceeds {cap} bytes"})
            continue
        try:
            text = raw.decode("utf-8").strip()
        except UnicodeDecodeError:
            respond(None, error={"code": -32700, "message": "parse error"})
            continue
        if text:
            _process_line(text)


if __name__ == "__main__":
    main()
