"""Fail-closed gate before a ComfyUI job may sit in QUEUED.

`preflight` talks only to the injected probe. `prepare_queue` adapts a neutral
packet, runs prompt guardrails, then the probe. It stops at QUEUED. A refused
job does not carry an API-format workflow.
"""
from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import Any, Protocol

from kubrick.adapters.adapt_provider import adapt
from kubrick.prompts.prompt_guardrails import GUARDRAIL_BLOCKING, guardrail_findings
from kubrick.providers.comfyui_job import (
    FAILED,
    IDLE,
    PREFLIGHT_FAILED,
    PREFLIGHT_PASSED,
    QUEUED,
    START_PREFLIGHT,
    transition,
)

_ROUTES = frozenset({"local", "cloud"})


class EndpointProbe(Protocol):
    """One look at a ComfyUI endpoint. Implementations must not be invented here."""

    def inspect(self, endpoint: str) -> Mapping[str, Any]:
        """Return reachability, route, and the names the endpoint reports."""


def preflight(
    request: Mapping[str, Any],
    probe: EndpointProbe,
    *,
    models: Sequence[str] = (),
    loras: Sequence[str] = (),
    nodes: Sequence[str] = (),
) -> dict[str, Any]:
    """Check route, reachability, and inventory. Do not open a socket here."""
    endpoint = _endpoint(request)
    route = request.get("route")
    if not isinstance(route, str) or route not in _ROUTES:
        return _report(
            "NOT_COMPUTABLE",
            [_error("ROUTE_UNDECLARED", "ComfyUI route must be local or cloud")],
            endpoint,
        )
    parsed, shape_error = _declared_names(request, models, loras, nodes)
    if shape_error is not None:
        return _report("NOT_COMPUTABLE", [shape_error], endpoint)
    if endpoint is None:
        return _report(
            "NOT_COMPUTABLE",
            [_error("ENDPOINT_MISSING", "ComfyUI endpoint is missing")],
            None,
        )
    try:
        view = probe.inspect(endpoint)
    except Exception as exc:
        message = str(exc).strip() or exc.__class__.__name__
        return _report("NOT_COMPUTABLE", [_error("PROBE_ERROR", message)], endpoint)
    if not isinstance(view, Mapping):
        return _report(
            "NOT_COMPUTABLE",
            [_error("PROBE_INCOMPLETE", "ComfyUI probe returned no inventory")],
            endpoint,
        )
    reachable = view.get("reachable")
    if reachable is False:
        return _report(
            "NOT_COMPUTABLE",
            [_error("ENDPOINT_UNREACHABLE", "ComfyUI endpoint is unreachable")],
            endpoint,
        )
    if reachable is not True:
        return _report(
            "NOT_COMPUTABLE",
            [_error("PROBE_INCOMPLETE", "ComfyUI probe did not report reachability")],
            endpoint,
        )
    probed_route = view.get("route")
    if not isinstance(probed_route, str) or probed_route not in _ROUTES:
        return _report(
            "NOT_COMPUTABLE",
            [_error("ROUTE_UNKNOWN", "ComfyUI probe did not report a local or cloud route")],
            endpoint,
        )
    if probed_route != route:
        return _report(
            "PREFLIGHT_FAILED",
            [_error(
                "ROUTE_MISMATCH",
                f"declared route {route} does not match the probe route {probed_route}",
            )],
            endpoint,
        )
    inventory, missing_keys = _inventory(view)
    if missing_keys:
        joined = ", ".join(missing_keys)
        return _report(
            "NOT_COMPUTABLE",
            [_error("PROBE_INCOMPLETE", f"ComfyUI probe did not report {joined}")],
            endpoint,
        )
    errors = _missing("MODEL_MISSING", "checkpoint", parsed[0], inventory[0])
    errors.extend(_missing("LORA_MISSING", "LoRA", parsed[1], inventory[1]))
    errors.extend(_missing("NODE_MISSING", "node", parsed[2], inventory[2]))
    if errors:
        return _report("PREFLIGHT_FAILED", errors, endpoint, route=route)
    return _report("READY", [], endpoint, route=route)


def prepare_queue(
    packet: Mapping[str, Any],
    request: Mapping[str, Any],
    probe: EndpointProbe,
) -> dict[str, Any]:
    """Adapt, guard, and preflight. The returned job is PROPOSED and at most QUEUED."""
    steps = [_step(IDLE, START_PREFLIGHT)]
    state = steps[-1]["state"]
    if not isinstance(packet, Mapping):
        steps.append(_step(state, PREFLIGHT_FAILED))
        return _job(
            steps[-1]["state"],
            steps,
            "INVALID",
            [_error("PACKET_INVALID", "ComfyUI packet must be an object")],
        )
    try:
        adapted = adapt(dict(packet), "comfyui")
    except Exception as exc:
        steps.append(_step(state, PREFLIGHT_FAILED))
        message = str(exc).strip() or exc.__class__.__name__
        return _job(steps[-1]["state"], steps, "NOT_COMPUTABLE", [_error("ADAPTER_ERROR", message)])
    validation = adapted.get("validation") if isinstance(adapted, Mapping) else None
    if not isinstance(validation, Mapping) or validation.get("status") != "VALID":
        steps.append(_step(state, PREFLIGHT_FAILED))
        messages = []
        if isinstance(validation, Mapping):
            raw_errors = validation.get("errors")
            if isinstance(raw_errors, Sequence) and not isinstance(raw_errors, (str, bytes)):
                messages = [str(item) for item in raw_errors]
        if not messages:
            messages = ["neutral adapter packet is not valid"]
        _strip_workflows(adapted)
        return _job(
            steps[-1]["state"],
            steps,
            "INVALID",
            [_error("PACKET_INVALID", item) for item in messages],
            adapted=adapted,
        )
    blocked, warnings = _guardrails(adapted)
    if blocked:
        steps.append(_step(state, PREFLIGHT_FAILED))
        _strip_workflows(adapted)
        return _job(
            steps[-1]["state"],
            steps,
            "PREFLIGHT_FAILED",
            blocked,
            warnings=warnings,
            adapted=adapted,
        )
    needed = _workflow_requirements(adapted)
    if needed is None:
        steps.append(_step(state, PREFLIGHT_FAILED))
        _strip_workflows(adapted)
        return _job(
            steps[-1]["state"],
            steps,
            "NOT_COMPUTABLE",
            [_error("WORKFLOW_MISSING", "ComfyUI packet has no API-format workflow")],
            warnings=warnings,
            adapted=adapted,
        )
    duplicate = _duplicate_frame_key(adapted)
    if duplicate is not None:
        steps.append(_step(state, PREFLIGHT_FAILED))
        _strip_workflows(adapted)
        return _job(
            steps[-1]["state"],
            steps,
            "NOT_COMPUTABLE",
            [_error("DUPLICATE_FRAME_ID", f"ComfyUI frame id {duplicate} is repeated")],
            warnings=warnings,
            adapted=adapted,
        )
    report = preflight(
        request,
        probe,
        models=needed[0],
        loras=needed[1],
        nodes=needed[2],
    )
    event = PREFLIGHT_PASSED if report["status"] == "READY" else PREFLIGHT_FAILED
    steps.append(_step(state, event))
    final = steps[-1]["state"]
    if final != QUEUED:
        _strip_workflows(adapted)
        return _job(
            final,
            steps,
            str(report["status"]),
            list(report["errors"]),
            warnings=warnings,
            adapted=adapted,
            endpoint=report.get("endpoint"),
        )
    return _job(
        final,
        steps,
        "QUEUED",
        [],
        warnings=warnings,
        adapted=adapted,
        endpoint=report.get("endpoint"),
        route=report.get("route"),
        workflows=_workflows(adapted),
    )


def _step(state: str, event: str) -> dict[str, Any]:
    moved = transition(state, event)
    if moved["allowed"] is not True or moved["state"] == state:
        raise RuntimeError(f"comfyui lifecycle refused {state} {event}")
    return moved


def _job(
    state: str,
    steps: list[dict[str, Any]],
    status: str,
    errors: list[dict[str, str]],
    *,
    warnings: list[dict[str, str]] | None = None,
    adapted: dict[str, Any] | None = None,
    endpoint: object = None,
    route: object = None,
    workflows: dict[str, Any] | None = None,
) -> dict[str, Any]:
    result: dict[str, Any] = {
        "provider": "comfyui",
        "authority": "PROPOSED",
        "state": state,
        "status": status,
        "errors": errors,
        "warnings": warnings or [],
        "route": route if state == QUEUED else None,
        "endpoint": endpoint if isinstance(endpoint, str) else None,
        "transitions": steps,
    }
    if adapted is not None:
        result["adapted"] = adapted
    if workflows is not None:
        result["workflows"] = workflows
    if state not in {QUEUED, FAILED}:
        result["state"] = FAILED
        result["status"] = "NOT_COMPUTABLE"
        result["errors"] = [
            _error("LIFECYCLE_BROKEN", "ComfyUI preflight ended outside QUEUED or FAILED"),
        ]
    return result


def _guardrails(adapted: Mapping[str, Any]) -> tuple[list[dict[str, str]], list[dict[str, str]]]:
    blocked: list[dict[str, str]] = []
    warnings: list[dict[str, str]] = []
    frames = adapted.get("frames")
    if not isinstance(frames, Sequence) or isinstance(frames, (str, bytes)):
        return [_error("PACKET_INVALID", "ComfyUI frames are missing")], []
    for frame in frames:
        if not isinstance(frame, Mapping):
            blocked.append(_error("PACKET_INVALID", "ComfyUI frame is not an object"))
            continue
        findings = guardrail_findings(str(frame.get("prompt") or ""), frame)
        frame_id = frame.get("frame_id")
        label = frame_id if isinstance(frame_id, str) and frame_id else "frame"
        for finding in findings:
            code = str(finding.get("code") or "")
            item = _error(code, f"{label}: {finding.get('message') or code}")
            if code in GUARDRAIL_BLOCKING:
                blocked.append(item)
            else:
                warnings.append(item)
    return blocked, warnings


def _workflow_requirements(
    adapted: Mapping[str, Any],
) -> tuple[list[str], list[str], list[str]] | None:
    frames = adapted.get("frames")
    if not isinstance(frames, Sequence) or isinstance(frames, (str, bytes)) or not frames:
        return None
    models: list[str] = []
    loras: list[str] = []
    nodes: list[str] = []
    for frame in frames:
        if not isinstance(frame, Mapping):
            return None
        workflow = frame.get("workflow")
        if not isinstance(workflow, Mapping) or not workflow:
            return None
        for node in workflow.values():
            if not isinstance(node, Mapping):
                return None
            class_type = node.get("class_type")
            if not isinstance(class_type, str) or not class_type.strip():
                return None
            _add(nodes, class_type.strip())
            inputs = node.get("inputs")
            if not isinstance(inputs, Mapping):
                return None
            if class_type == "CheckpointLoaderSimple":
                ckpt = inputs.get("ckpt_name")
                if not isinstance(ckpt, str) or not ckpt.strip():
                    return None
                _add(models, ckpt.strip())
            if class_type == "LoraLoader":
                lora = inputs.get("lora_name")
                if not isinstance(lora, str) or not lora.strip():
                    return None
                _add(loras, lora.strip())
    return models, loras, nodes


def _declared_names(
    request: Mapping[str, Any],
    models: Sequence[str],
    loras: Sequence[str],
    nodes: Sequence[str],
) -> tuple[tuple[list[str], list[str], list[str]], dict[str, str] | None]:
    groups = []
    for label, base, extra in (
        ("required_models", models, request.get("required_models")),
        ("required_loras", loras, request.get("required_loras")),
        ("required_nodes", nodes, request.get("required_nodes")),
    ):
        parsed = _name_list(extra, label)
        if isinstance(parsed, dict):
            return ([], [], []), parsed
        merged: list[str] = []
        for item in [*base, *parsed]:
            _add(merged, item)
        groups.append(merged)
    return (groups[0], groups[1], groups[2]), None


def _name_list(value: object, label: str) -> list[str] | dict[str, str]:
    if value is None:
        return []
    if isinstance(value, (str, bytes)) or not isinstance(value, Sequence):
        return _error("REQUEST_INVALID", f"{label} must be a list of names")
    names: list[str] = []
    for item in value:
        if not isinstance(item, str) or not item.strip():
            return _error("REQUEST_INVALID", f"{label} must be a list of names")
        names.append(item.strip())
    return names


def _inventory(
    view: Mapping[str, Any],
) -> tuple[tuple[set[str], set[str], set[str]], list[str]]:
    missing: list[str] = []
    found: list[set[str]] = []
    for key in ("models", "loras", "nodes"):
        raw = view.get(key)
        if isinstance(raw, (str, bytes)) or not isinstance(raw, Sequence):
            missing.append(key)
            found.append(set())
            continue
        names: set[str] = set()
        for item in raw:
            if isinstance(item, str) and item.strip():
                names.add(item.strip())
        found.append(names)
    return (found[0], found[1], found[2]), missing


def _missing(
    code: str,
    kind: str,
    needed: Sequence[str],
    present: set[str],
) -> list[dict[str, str]]:
    return [
        _error(code, f"{kind} {name} is not on the endpoint")
        for name in needed
        if name not in present
    ]


def _frame_key(frame: Mapping[str, Any], index: int) -> str:
    frame_id = frame.get("frame_id")
    if isinstance(frame_id, str) and frame_id:
        return frame_id
    return f"frame-{index + 1}"


def _duplicate_frame_key(adapted: Mapping[str, Any]) -> str | None:
    frames = adapted.get("frames")
    if not isinstance(frames, Sequence) or isinstance(frames, (str, bytes)):
        return None
    seen: set[str] = set()
    for index, frame in enumerate(frames):
        if not isinstance(frame, Mapping):
            continue
        key = _frame_key(frame, index)
        if key in seen:
            return key
        seen.add(key)
    return None


def _workflows(adapted: Mapping[str, Any]) -> dict[str, Any]:
    found: dict[str, Any] = {}
    frames = adapted.get("frames")
    if not isinstance(frames, Sequence) or isinstance(frames, (str, bytes)):
        return found
    for index, frame in enumerate(frames):
        if not isinstance(frame, Mapping):
            continue
        workflow = frame.get("workflow")
        if isinstance(workflow, Mapping):
            found[_frame_key(frame, index)] = dict(workflow)
    return found


def _strip_workflows(adapted: dict[str, Any]) -> None:
    frames = adapted.get("frames")
    if not isinstance(frames, list):
        return
    for frame in frames:
        if isinstance(frame, dict):
            frame.pop("workflow", None)


def _endpoint(request: Mapping[str, Any]) -> str | None:
    raw = request.get("endpoint")
    if not isinstance(raw, str) or not raw.strip():
        return None
    return raw.strip()


def _add(items: list[str], name: str) -> None:
    if name not in items:
        items.append(name)


def _error(code: str, message: str) -> dict[str, str]:
    return {"code": code, "message": message}


def _report(
    status: str,
    errors: list[dict[str, str]],
    endpoint: str | None,
    *,
    route: str | None = None,
) -> dict[str, Any]:
    return {
        "status": status,
        "errors": errors,
        "endpoint": endpoint,
        "route": route,
    }
