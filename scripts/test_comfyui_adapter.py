"""External behavior of the comfyui provider adapter."""
from __future__ import annotations

import copy
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import yaml

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))
sys.path.insert(0, str(ROOT / "scripts"))

from adapt_provider import PROVIDERS, adapt  # noqa: E402

from kubrick.providers.provider_capabilities import (  # noqa: E402
    check_image_adapt,
    check_video_adapt,
)
from kubrick.runtime.runtime_identity import provider_adapter_identity  # noqa: E402
from kubrick.surfaces.surface_image import image_adapt  # noqa: E402

PY = sys.executable


def _packet(**params: object) -> dict[str, Any]:
    frame_params: dict[str, object] = {"ckpt_name": "sdxl.safetensors"}
    frame_params.update(params)
    return {
        "adapter_id": "kubrick-generic-adapter-v1",
        "provider": "generic",
        "source_graph_id": "graph-comfy",
        "mode": "storyboard",
        "shared_constraints": {
            "visual_identity": ["doorway threshold geometry", "cold metal badge"],
            "continuity_rules": ["preserve graph identity"],
            "prohibited_resets": ["badge ownership without transfer"],
            "negative_constraints": ["no continuity reset"],
        },
        "frames": [
            {
                "frame_id": "frame-001",
                "prompt": (
                    "doorway threshold geometry; cold metal badge; "
                    "motif ownership badge: supervisor; residue persists: badge scratch; "
                    "required object: cracked badge"
                ),
                "state_constraints": ["node badge: held"],
                "continuity_from_previous": ["preserve graph identity graph-comfy"],
                "provider_parameters": frame_params,
            }
        ],
        "private_state_policy": {
            "graph_mutation_allowed": False,
            "pattern_links_exposed": False,
            "lexicon_links_exposed": False,
        },
        "validation": {"status": "VALID", "errors": []},
    }


def _errors(result: dict[str, Any]) -> list[str]:
    return [str(item) for item in result["validation"]["errors"]]


def test_adapter_emits_one_deterministic_api_graph() -> None:
    source = _packet()
    before = copy.deepcopy(source)
    first = adapt(source, "comfyui")
    second = adapt(source, "comfyui")
    assert source == before
    assert first == second
    assert first["validation"]["status"] == "VALID"
    assert first["provider"] == "comfyui"
    assert first["source_graph_id"] == "graph-comfy"
    frame = first["frames"][0]
    workflow = frame["workflow"]
    assert list(workflow) == ["1", "2", "3", "4", "5", "6", "7"]
    assert workflow["1"]["class_type"] == "CheckpointLoaderSimple"
    assert workflow["1"]["inputs"] == {"ckpt_name": "sdxl.safetensors"}
    assert "motif ownership badge: supervisor" in workflow["2"]["inputs"]["text"]
    assert "residue persists: badge scratch" in workflow["2"]["inputs"]["text"]
    assert "preserve graph identity graph-comfy" in workflow["2"]["inputs"]["text"]
    assert workflow["3"]["inputs"]["text"] == "no continuity reset"
    assert workflow["4"]["inputs"] == {"width": 1280, "height": 720, "batch_size": 1}
    sampler = workflow["5"]["inputs"]
    assert sampler["seed"] == 0
    assert sampler["steps"] == 20
    assert sampler["cfg"] == 7.0
    assert sampler["sampler_name"] == "euler"
    assert sampler["scheduler"] == "normal"
    assert sampler["denoise"] == 1.0
    assert sampler["model"] == ["1", 0]
    assert workflow["6"]["inputs"]["vae"] == ["1", 2]
    assert workflow["7"]["inputs"]["filename_prefix"] == "kubrick"
    assert frame["generation_parameters"]["identity_lock"] is True
    assert frame["generation_parameters"]["workflow_format"] == "comfyui_api"
    assert json.loads(json.dumps(workflow)) == workflow
    assert "comfyui" in PROVIDERS


def test_portrait_aspect_and_explicit_frame_size() -> None:
    portrait = adapt(_packet(), "comfyui")
    # Default aspect is 16:9. A declared 9:16 frame replaces it.
    packet = _packet()
    packet["frames"][0]["provider_parameters"]["aspect_ratio"] = "9:16"
    adapted = adapt(packet, "comfyui")
    assert adapted["frames"][0]["workflow"]["4"]["inputs"]["width"] == 720
    assert adapted["frames"][0]["workflow"]["4"]["inputs"]["height"] == 1280
    sized = _packet(width=1024, height=768, seed=4, steps=12, cfg=3, filename_prefix="board")
    rendered = adapt(sized, "comfyui")["frames"][0]["workflow"]
    assert rendered["4"]["inputs"]["width"] == 1024
    assert rendered["4"]["inputs"]["height"] == 768
    assert rendered["5"]["inputs"]["seed"] == 4
    assert rendered["5"]["inputs"]["steps"] == 12
    assert rendered["5"]["inputs"]["cfg"] == 3
    assert rendered["7"]["inputs"]["filename_prefix"] == "board"
    assert portrait["frames"][0]["workflow"]["4"]["inputs"]["width"] == 1280


def test_lora_chain_keeps_the_checkpoint_vae() -> None:
    packet = _packet(lora_names=["badge.safetensors"], lora_strengths=[0.5])
    workflow = adapt(packet, "comfyui")["frames"][0]["workflow"]
    assert list(workflow) == ["1", "2", "3", "4", "5", "6", "7", "8"]
    assert workflow["8"]["class_type"] == "LoraLoader"
    assert workflow["8"]["inputs"]["lora_name"] == "badge.safetensors"
    assert workflow["8"]["inputs"]["strength_model"] == 0.5
    assert workflow["2"]["inputs"]["clip"] == ["8", 1]
    assert workflow["5"]["inputs"]["model"] == ["8", 0]
    assert workflow["6"]["inputs"]["vae"] == ["1", 2]


def _without_checkpoint() -> dict[str, Any]:
    packet = _packet()
    packet["frames"][0]["provider_parameters"] = {}
    return packet


def test_illegal_parameters_fail_closed_without_a_graph() -> None:
    cases = [
        _packet(ckpt_name=None),
        _without_checkpoint(),
        _packet(width=100, height=100),
        _packet(width=8200, height=8200),
        _packet(width=1280),
        _packet(seed=True),
        _packet(seed=-1),
        _packet(filename_prefix="kubrick/shot"),
        _packet(lora_names=["badge.safetensors"], lora_strengths=[0.5, 0.5]),
        _packet(aspect_ratio="2:1"),
    ]
    for item in cases:
        result = adapt(item, "comfyui")
        assert result["validation"]["status"] == "INVALID", item
        assert "workflow" not in result["frames"][0]
        assert result["frames"][0]["generation_parameters"]["identity_lock"] is True
        assert _errors(result)


def test_private_prompt_text_does_not_reach_the_graph() -> None:
    packet = _packet()
    packet["frames"][0]["prompt"] = "doorway threshold geometry pattern_links secret"
    packet["shared_constraints"]["visual_identity"] = ["doorway threshold geometry"]
    result = adapt(packet, "comfyui")
    assert result["validation"]["status"] == "INVALID"
    assert result["frames"][0]["prompt"] == ""
    dumped = json.dumps(result["frames"][0].get("workflow"))
    assert "pattern_links" not in dumped
    assert "pattern_links" not in json.dumps(result["validation"])


def test_cross_provider_packet_and_graph_mutation_are_refused() -> None:
    crossed = _packet()
    crossed["provider"] = "flux"
    refused = adapt(crossed, "comfyui")
    assert refused["validation"]["status"] == "INVALID"
    assert any("incompatible" in item for item in _errors(refused))
    mutable = _packet()
    mutable["private_state_policy"]["graph_mutation_allowed"] = True
    blocked = adapt(mutable, "comfyui")
    assert any("graph_mutation_allowed" in item for item in _errors(blocked))


def test_comfyui_is_image_only() -> None:
    assert check_image_adapt("comfyui") is None
    refused = check_video_adapt("comfyui")
    assert isinstance(refused, dict)
    assert refused["code"] == "PROVIDER_CAPABILITY"
    assert "comfyui" in str(refused["message"])


def test_image_surface_keeps_the_checkpoint() -> None:
    phrase = "doorway threshold geometry"
    payload = {
        "source_graph_id": "graph-comfy",
        "shared_constraints": {
            "visual_identity": [phrase],
            "negative_constraints": ["no continuity reset"],
        },
        "frames": [
            {
                "frame_id": "frame-001",
                "prompt": phrase,
                "state_constraints": [],
                "continuity_from_previous": [],
                "provider_parameters": {"ckpt_name": "sdxl.safetensors"},
            }
        ],
    }
    meta = image_adapt(json.dumps(payload), "proj", "comfyui")
    assert meta["status"] != "NOT_COMPUTABLE"
    workflow = meta["result"]["adapted_packet"]["frames"][0]["workflow"]
    assert workflow["1"]["inputs"]["ckpt_name"] == "sdxl.safetensors"


def test_adapter_identity_includes_the_comfyui_modules() -> None:
    first = provider_adapter_identity("comfyui")
    second = provider_adapter_identity("comfyui")
    assert first == second
    assert first.startswith("sha256:")
    assert first != provider_adapter_identity("flux")


def test_cli_writes_a_workflow_and_refuses_a_missing_checkpoint(tmp_path: Path) -> None:
    help_proc = subprocess.run(
        [PY, str(ROOT / "scripts" / "adapt_provider.py"), "--help"],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )
    assert help_proc.returncode == 0
    assert "comfyui" in help_proc.stdout
    compile_help = subprocess.run(
        [PY, str(ROOT / "scripts" / "kubrick_compile.py"), "--help"],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )
    assert compile_help.returncode == 0
    assert "comfyui" in compile_help.stdout
    packet_path = tmp_path / "packet.yaml"
    output_path = tmp_path / "comfyui.yaml"
    packet_path.write_text(yaml.safe_dump(_packet()), encoding="utf-8")
    written = subprocess.run(
        [
            PY,
            str(ROOT / "scripts" / "adapt_provider.py"),
            "--packet",
            str(packet_path),
            "--provider",
            "comfyui",
            "--output",
            str(output_path),
        ],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )
    assert written.returncode == 0, written.stderr
    saved = yaml.safe_load(output_path.read_text(encoding="utf-8"))
    assert saved["frames"][0]["workflow"]["5"]["class_type"] == "KSampler"
    bare = _packet()
    bare["frames"][0]["provider_parameters"] = {}
    bare_path = tmp_path / "bare.yaml"
    bare_path.write_text(yaml.safe_dump(bare), encoding="utf-8")
    refused = subprocess.run(
        [
            PY,
            str(ROOT / "scripts" / "adapt_provider.py"),
            "--packet",
            str(bare_path),
            "--provider",
            "comfyui",
        ],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )
    assert refused.returncode == 1
    manifest = json.loads((ROOT / "kubrick.manifest.yaml").read_text(encoding="utf-8"))
    assert "comfyui" in manifest["providers"]
    assert "comfyui" in (ROOT / "SKILL.md").read_text(encoding="utf-8")
