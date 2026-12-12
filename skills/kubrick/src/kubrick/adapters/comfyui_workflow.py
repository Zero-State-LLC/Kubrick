"""Deterministic ComfyUI API-format graphs for one adapted frame.

The graph is syntax. It does not load a checkpoint or contact a server.
A frame with a missing or illegal parameter returns errors and no graph.
"""
from __future__ import annotations

import math
import re
from collections.abc import Mapping, Sequence
from typing import Any

_TOKEN = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$")
_ASPECT_SIZE: dict[str, tuple[int, int]] = {
    "16:9": (1280, 720),
    "9:16": (720, 1280),
    "1:1": (1024, 1024),
    "4:3": (1024, 768),
    "3:2": (1216, 832),
    "21:9": (1536, 640),
}
_MAX_SIDE = 8192
_SEED_MAX = 2**64 - 1
_DEFAULT_STEPS = 20
_DEFAULT_CFG = 7.0
_DEFAULT_SAMPLER = "euler"
_DEFAULT_SCHEDULER = "normal"
_DEFAULT_PREFIX = "kubrick"


def apply_comfyui_workflow(
    rendered: dict[str, Any],
    frame: Mapping[str, Any],
    *,
    aspect: str,
) -> list[str]:
    """Attach generation parameters and, when the frame is legal, a workflow."""
    rendered.pop("workflow", None)
    params = frame.get("provider_parameters")
    if params is None:
        params = {}
    if not isinstance(params, Mapping):
        rendered["generation_parameters"] = _policy()
        return ["comfyui provider parameters must be an object"]
    workflow, errors, parsed = _build(
        str(rendered.get("prompt") or ""),
        _negative(rendered),
        params,
        aspect,
    )
    rendered["generation_parameters"] = {**_policy(), **parsed} if not errors else _policy()
    if not errors and workflow is not None:
        rendered["workflow"] = workflow
    return errors


def _policy() -> dict[str, Any]:
    return {
        "identity_lock": True,
        "variation_policy": "mutate only declared frame deltas",
        "workflow_format": "comfyui_api",
    }


def _negative(rendered: Mapping[str, Any]) -> str:
    text = rendered.get("negative_prompt")
    if isinstance(text, str):
        return text
    values = rendered.get("negative_constraints")
    if not isinstance(values, Sequence) or isinstance(values, (str, bytes)):
        return ""
    return ", ".join(str(item) for item in values)


def _build(
    prompt: str,
    negative: str,
    params: Mapping[str, Any],
    aspect: str,
) -> tuple[dict[str, Any] | None, list[str], dict[str, Any]]:
    errors: list[str] = []
    ckpt = _token(params.get("ckpt_name"), "", "checkpoint name", errors, required=True)
    width, height = _frame_size(params, aspect, errors)
    seed = _seed(params.get("seed"), errors)
    steps = _steps(params.get("steps"), errors)
    cfg = _cfg(params.get("cfg"), errors)
    sampler = _token(params.get("sampler_name"), _DEFAULT_SAMPLER, "sampler name", errors)
    scheduler = _token(params.get("scheduler"), _DEFAULT_SCHEDULER, "scheduler", errors)
    prefix = _token(params.get("filename_prefix"), _DEFAULT_PREFIX, "filename prefix", errors)
    loras, strengths = _loras(params, errors)
    parsed = {
        "ckpt_name": ckpt,
        "width": width,
        "height": height,
        "seed": seed,
        "steps": steps,
        "cfg": cfg,
        "sampler_name": sampler,
        "scheduler": scheduler,
        "filename_prefix": prefix,
        "lora_names": loras,
    }
    if errors or width is None or height is None:
        return None, errors, {}
    model_ref, clip_ref, lora_nodes = _lora_nodes(loras, strengths)
    graph: dict[str, Any] = {
        "1": {
            "class_type": "CheckpointLoaderSimple",
            "inputs": {"ckpt_name": ckpt},
        },
        "2": {
            "class_type": "CLIPTextEncode",
            "inputs": {"text": prompt, "clip": clip_ref},
        },
        "3": {
            "class_type": "CLIPTextEncode",
            "inputs": {"text": negative, "clip": clip_ref},
        },
        "4": {
            "class_type": "EmptyLatentImage",
            "inputs": {"width": width, "height": height, "batch_size": 1},
        },
        "5": {
            "class_type": "KSampler",
            "inputs": {
                "seed": seed,
                "steps": steps,
                "cfg": cfg,
                "sampler_name": sampler,
                "scheduler": scheduler,
                "denoise": 1.0,
                "model": model_ref,
                "positive": ["2", 0],
                "negative": ["3", 0],
                "latent_image": ["4", 0],
            },
        },
        "6": {
            "class_type": "VAEDecode",
            "inputs": {"samples": ["5", 0], "vae": ["1", 2]},
        },
        "7": {
            "class_type": "SaveImage",
            "inputs": {"filename_prefix": prefix, "images": ["6", 0]},
        },
    }
    graph.update(lora_nodes)
    return graph, errors, parsed


def _token(
    value: object,
    default: str,
    label: str,
    errors: list[str],
    *,
    required: bool = False,
) -> str:
    if value is None:
        if required:
            errors.append(f"comfyui {label} missing")
        return default
    if isinstance(value, str) and _TOKEN.fullmatch(value):
        return value
    errors.append(f"comfyui {label} must be a single token")
    return default


def _frame_size(
    params: Mapping[str, Any],
    aspect: str,
    errors: list[str],
) -> tuple[int | None, int | None]:
    has_width = "width" in params
    has_height = "height" in params
    if has_width != has_height:
        errors.append("comfyui frame width and height must both be set")
        return None, None
    if has_width and has_height:
        width = _side(params.get("width"), "width", errors)
        height = _side(params.get("height"), "height", errors)
        return width, height
    pair = _ASPECT_SIZE.get(aspect)
    if pair is None:
        errors.append(f"comfyui aspect {aspect} has no declared frame size")
        return None, None
    return pair


def _side(value: object, label: str, errors: list[str]) -> int | None:
    if isinstance(value, bool) or not isinstance(value, int):
        errors.append(f"comfyui frame {label} must be a positive multiple of 8, at most 8192")
        return None
    if value <= 0 or value % 8 != 0 or value > _MAX_SIDE:
        errors.append(f"comfyui frame {label} must be a positive multiple of 8, at most 8192")
        return None
    return value


def _seed(value: object, errors: list[str]) -> int:
    if value is None:
        return 0
    if isinstance(value, bool) or not isinstance(value, int) or value < 0 or value > _SEED_MAX:
        errors.append("comfyui seed must be a non-negative integer")
        return 0
    return value


def _steps(value: object, errors: list[str]) -> int:
    if value is None:
        return _DEFAULT_STEPS
    if isinstance(value, bool) or not isinstance(value, int) or value <= 0:
        errors.append("comfyui steps must be a positive integer")
        return _DEFAULT_STEPS
    return value


def _cfg(value: object, errors: list[str]) -> float:
    if value is None:
        return _DEFAULT_CFG
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        errors.append("comfyui cfg must be a finite number")
        return _DEFAULT_CFG
    number = float(value)
    if not math.isfinite(number) or number < 0:
        errors.append("comfyui cfg must be a finite number")
        return _DEFAULT_CFG
    return number


def _loras(
    params: Mapping[str, Any],
    errors: list[str],
) -> tuple[list[str], list[float]]:
    raw = params.get("lora_names")
    if raw is None:
        names: list[str] = []
    elif isinstance(raw, str) or isinstance(raw, bytes) or not isinstance(raw, Sequence):
        errors.append("comfyui lora names must be a list of tokens")
        return [], []
    else:
        names = []
        for item in raw:
            if not isinstance(item, str) or _TOKEN.fullmatch(item) is None:
                errors.append("comfyui lora names must be a list of tokens")
                return [], []
            names.append(item)
    raw_strength = params.get("lora_strengths")
    if raw_strength is None:
        return names, [1.0 for _ in names]
    if isinstance(raw_strength, (str, bytes)) or not isinstance(raw_strength, Sequence):
        errors.append("comfyui lora strengths must align with lora names")
        return names, []
    strengths: list[float] = []
    for item in raw_strength:
        if isinstance(item, bool) or not isinstance(item, (int, float)):
            errors.append("comfyui lora strengths must align with lora names")
            return names, []
        if not math.isfinite(float(item)):
            errors.append("comfyui lora strengths must align with lora names")
            return names, []
        strengths.append(float(item))
    if len(strengths) != len(names):
        errors.append("comfyui lora strengths must align with lora names")
        return names, []
    return names, strengths


def _lora_nodes(
    names: Sequence[str],
    strengths: Sequence[float],
) -> tuple[list[Any], list[Any], dict[str, Any]]:
    model: list[Any] = ["1", 0]
    clip: list[Any] = ["1", 1]
    nodes: dict[str, Any] = {}
    for index, name in enumerate(names):
        node_id = str(8 + index)
        strength = strengths[index] if index < len(strengths) else 1.0
        nodes[node_id] = {
            "class_type": "LoraLoader",
            "inputs": {
                "model": model,
                "clip": clip,
                "lora_name": name,
                "strength_model": strength,
                "strength_clip": strength,
            },
        }
        model = [node_id, 0]
        clip = [node_id, 1]
    return model, clip, nodes
