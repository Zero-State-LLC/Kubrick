"""External behavior of the ComfyUI preflight gate. The probe is a fake."""
from __future__ import annotations

import copy
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "src"))

from kubrick.providers.comfyui_preflight import preflight, prepare_queue  # noqa: E402

NODES = [
    "CheckpointLoaderSimple",
    "CLIPTextEncode",
    "EmptyLatentImage",
    "KSampler",
    "VAEDecode",
    "SaveImage",
]


class RecordingProbe:
    def __init__(
        self,
        view: Any = None,
        exc: Exception | None = None,
    ) -> None:
        self.view: Any = {} if view is None else view
        self.exc = exc
        self.calls: list[str] = []

    def inspect(self, endpoint: str) -> Any:
        self.calls.append(endpoint)
        if self.exc is not None:
            raise self.exc
        return self.view


def _packet(**params: object) -> dict[str, Any]:
    frame_params: dict[str, object] = {"ckpt_name": "sdxl.safetensors"}
    frame_params.update(params)
    return {
        "provider": "generic",
        "source_graph_id": "graph-comfy",
        "mode": "storyboard",
        "shared_constraints": {
            "visual_identity": ["doorway threshold geometry"],
            "continuity_rules": ["preserve graph identity"],
            "prohibited_resets": [],
            "negative_constraints": ["no continuity reset"],
        },
        "frames": [
            {
                "frame_id": "frame-001",
                "prompt": "doorway threshold geometry",
                "state_constraints": [],
                "continuity_from_previous": [],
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


def _view(**overrides: object) -> dict[str, Any]:
    view: dict[str, Any] = {
        "reachable": True,
        "route": "local",
        "models": ["sdxl.safetensors"],
        "loras": [],
        "nodes": list(NODES),
    }
    view.update(overrides)
    return view


def _request(**overrides: object) -> dict[str, Any]:
    request: dict[str, Any] = {
        "endpoint": "http://127.0.0.1:8188",
        "route": "local",
    }
    request.update(overrides)
    return request


def _codes(result: dict[str, Any]) -> list[str]:
    return [str(item["code"]) for item in result["errors"]]


def test_ready_endpoint_queues_a_proposed_job() -> None:
    probe = RecordingProbe(_view())
    source = _packet()
    before = copy.deepcopy(source)
    result = prepare_queue(source, _request(endpoint="  http://127.0.0.1:8188  "), probe)
    assert source == before
    assert probe.calls == ["http://127.0.0.1:8188"]
    assert result["authority"] == "PROPOSED"
    assert result["state"] == "QUEUED"
    assert result["status"] == "QUEUED"
    assert result["route"] == "local"
    assert result["errors"] == []
    assert result["warnings"] == []
    assert [step["event"] for step in result["transitions"]] == [
        "start_preflight",
        "preflight_passed",
    ]
    workflow = result["workflows"]["frame-001"]
    assert workflow["1"]["inputs"]["ckpt_name"] == "sdxl.safetensors"
    assert workflow["5"]["class_type"] == "KSampler"
    assert "workflow" in result["adapted"]["frames"][0]


def test_public_host_stays_local_when_the_probe_says_local() -> None:
    probe = RecordingProbe(_view())
    source = _packet()
    result = prepare_queue(
        source,
        _request(endpoint="http://example.test:8188"),
        probe,
    )
    assert result["status"] == "QUEUED"
    assert probe.calls == ["http://example.test:8188"]
    assert source["frames"][0]["prompt"] == "doorway threshold geometry"


def test_loopback_url_does_not_imply_a_local_route() -> None:
    probe = RecordingProbe(_view(route="cloud"))
    result = prepare_queue(_packet(), _request(), probe)
    assert result["status"] == "PREFLIGHT_FAILED"
    assert result["state"] == "FAILED"
    assert result["route"] is None
    assert _codes(result) == ["ROUTE_MISMATCH"]
    assert "workflow" not in result["adapted"]["frames"][0]
    assert "workflows" not in result


def test_unreachable_endpoint_does_not_invent_inventory_errors() -> None:
    probe = RecordingProbe({"reachable": False})
    result = prepare_queue(_packet(), _request(), probe)
    assert result["status"] == "NOT_COMPUTABLE"
    assert _codes(result) == ["ENDPOINT_UNREACHABLE"]
    assert "MODEL_MISSING" not in _codes(result)
    assert "workflow" not in result["adapted"]["frames"][0]


def test_missing_endpoint_and_route_skip_the_probe() -> None:
    probe = RecordingProbe(_view())
    missing_endpoint = prepare_queue(_packet(), {"route": "local"}, probe)
    assert missing_endpoint["status"] == "NOT_COMPUTABLE"
    assert _codes(missing_endpoint) == ["ENDPOINT_MISSING"]
    assert probe.calls == []
    undeclared = prepare_queue(_packet(), {"endpoint": "http://127.0.0.1:8188"}, probe)
    assert _codes(undeclared) == ["ROUTE_UNDECLARED"]
    assert probe.calls == []
    edge = prepare_queue(_packet(), _request(route="edge"), probe)
    assert _codes(edge) == ["ROUTE_UNDECLARED"]
    assert probe.calls == []


def test_probe_errors_fail_closed() -> None:
    raised = RecordingProbe(exc=RuntimeError("connection refused"))
    result = prepare_queue(_packet(), _request(), raised)
    assert result["status"] == "NOT_COMPUTABLE"
    assert _codes(result) == ["PROBE_ERROR"]
    assert "connection refused" in result["errors"][0]["message"]
    blank = prepare_queue(_packet(), _request(), RecordingProbe(view=[]))
    assert _codes(blank) == ["PROBE_INCOMPLETE"]
    incomplete = prepare_queue(
        _packet(),
        _request(),
        RecordingProbe(_view(models=None, reachable=True)),
    )
    assert incomplete["status"] == "NOT_COMPUTABLE"
    assert _codes(incomplete) == ["PROBE_INCOMPLETE"]
    assert "MODEL_MISSING" not in _codes(incomplete)
    unknown_route = prepare_queue(_packet(), _request(), RecordingProbe(_view(route="edge")))
    assert _codes(unknown_route) == ["ROUTE_UNKNOWN"]
    string_flag = prepare_queue(_packet(), _request(), RecordingProbe(_view(reachable="true")))
    assert _codes(string_flag) == ["PROBE_INCOMPLETE"]


def test_non_string_probe_route_is_not_computable() -> None:
    listed = prepare_queue(_packet(), _request(), RecordingProbe(_view(route=["local"])))
    assert listed["status"] == "NOT_COMPUTABLE"
    assert listed["state"] == "FAILED"
    assert _codes(listed) == ["ROUTE_UNKNOWN"]
    assert "workflows" not in listed
    assert "workflow" not in listed["adapted"]["frames"][0]
    mapped = preflight(_request(), RecordingProbe(_view(route={"kind": "local"})))
    assert mapped["status"] == "NOT_COMPUTABLE"
    assert _codes(mapped) == ["ROUTE_UNKNOWN"]
    numbered = preflight(_request(), RecordingProbe(_view(route=1)))
    assert numbered["status"] == "NOT_COMPUTABLE"
    assert _codes(numbered) == ["ROUTE_UNKNOWN"]


def test_duplicate_frame_id_does_not_queue() -> None:
    probe = RecordingProbe(_view())
    packet = _packet()
    packet["frames"].append(copy.deepcopy(packet["frames"][0]))
    result = prepare_queue(packet, _request(), probe)
    assert probe.calls == []
    assert result["status"] == "NOT_COMPUTABLE"
    assert result["state"] == "FAILED"
    assert _codes(result) == ["DUPLICATE_FRAME_ID"]
    assert "frame-001" in result["errors"][0]["message"]
    assert "workflows" not in result
    assert "workflow" not in result["adapted"]["frames"][0]
    assert "workflow" not in result["adapted"]["frames"][1]


def test_distinct_frame_ids_queue_every_workflow() -> None:
    probe = RecordingProbe(_view())
    packet = _packet()
    second = copy.deepcopy(packet["frames"][0])
    second["frame_id"] = "frame-002"
    packet["frames"].append(second)
    result = prepare_queue(packet, _request(), probe)
    assert result["status"] == "QUEUED"
    assert set(result["workflows"]) == {"frame-001", "frame-002"}
    assert len(result["adapted"]["frames"]) == 2


def test_missing_model_lora_and_node_are_explicit() -> None:
    empty = prepare_queue(_packet(), _request(), RecordingProbe(_view(models=[])))
    assert empty["status"] == "PREFLIGHT_FAILED"
    assert _codes(empty) == ["MODEL_MISSING"]
    extra = prepare_queue(
        _packet(),
        _request(required_nodes=["ControlNetApply"]),
        RecordingProbe(_view()),
    )
    assert _codes(extra) == ["NODE_MISSING"]
    assert "ControlNetApply" in extra["errors"][0]["message"]
    no_sampler = prepare_queue(
        _packet(),
        _request(),
        RecordingProbe(_view(nodes=[name for name in NODES if name != "KSampler"])),
    )
    assert _codes(no_sampler) == ["NODE_MISSING"]
    assert "KSampler" in no_sampler["errors"][0]["message"]
    lora_packet = _packet(lora_names=["badge.safetensors"])
    missing_loader = prepare_queue(lora_packet, _request(), RecordingProbe(_view()))
    assert _codes(missing_loader) == ["LORA_MISSING", "NODE_MISSING"]
    assert "LoraLoader" in missing_loader["errors"][1]["message"]
    present_loader = prepare_queue(
        lora_packet,
        _request(),
        RecordingProbe(_view(nodes=[*NODES, "LoraLoader"], loras=[])),
    )
    assert _codes(present_loader) == ["LORA_MISSING"]
    both = prepare_queue(
        _packet(),
        _request(required_models=["other.safetensors", "third.safetensors"]),
        RecordingProbe(_view(models=["sdxl.safetensors"])),
    )
    assert _codes(both) == ["MODEL_MISSING", "MODEL_MISSING"]


def test_malformed_requirement_lists_skip_the_probe() -> None:
    probe = RecordingProbe(_view())
    result = prepare_queue(_packet(), _request(required_models="sdxl.safetensors"), probe)
    assert result["status"] == "NOT_COMPUTABLE"
    assert _codes(result) == ["REQUEST_INVALID"]
    assert probe.calls == []
    blank = preflight(_request(required_nodes=[""]), probe, nodes=list(NODES))
    assert blank["status"] == "NOT_COMPUTABLE"
    assert probe.calls == []


def test_blocking_guardrail_does_not_contact_the_endpoint() -> None:
    probe = RecordingProbe(_view())
    packet = _packet()
    phrase = "leave the lower third clear for the title"
    packet["frames"][0]["prompt"] = phrase
    packet["shared_constraints"]["visual_identity"] = [phrase]
    result = prepare_queue(packet, _request(), probe)
    assert probe.calls == []
    assert result["status"] == "PREFLIGHT_FAILED"
    assert result["state"] == "FAILED"
    assert _codes(result) == ["END_CARD_SPACE"]
    assert "workflows" not in result
    assert "workflow" not in result["adapted"]["frames"][0]


def test_guardrail_warning_still_queues() -> None:
    probe = RecordingProbe(_view())
    packet = _packet()
    packet["frames"][0]["prompt"] = "blue mug"
    packet["shared_constraints"]["visual_identity"] = ["blue mug"]
    result = prepare_queue(packet, _request(), probe)
    assert result["status"] == "QUEUED"
    assert [item["code"] for item in result["warnings"]] == ["PROP_LETTERING_UNLOCKED"]
    assert result["errors"] == []


def test_invalid_packet_and_adapter_exception_skip_the_probe() -> None:
    probe = RecordingProbe(_view())
    crossed = _packet()
    crossed["provider"] = "flux"
    refused = prepare_queue(crossed, _request(), probe)
    assert refused["status"] == "INVALID"
    assert refused["state"] == "FAILED"
    assert probe.calls == []
    assert any("incompatible" in item["message"] for item in refused["errors"])
    broken = prepare_queue(
        {**_packet(), "frames": ["not-a-frame"]},
        _request(),
        probe,
    )
    assert broken["status"] == "NOT_COMPUTABLE"
    assert _codes(broken) == ["ADAPTER_ERROR"]
    assert probe.calls == []


def test_preflight_ready_report_names_the_route() -> None:
    probe = RecordingProbe(_view(route="cloud", models=["sdxl.safetensors"]))
    report = preflight(
        _request(route="cloud"),
        probe,
        models=["sdxl.safetensors"],
        nodes=list(NODES),
    )
    assert report == {
        "status": "READY",
        "errors": [],
        "endpoint": "http://127.0.0.1:8188",
        "route": "cloud",
    }


def test_gate_modules_do_not_import_network_clients() -> None:
    root = ROOT / "src" / "kubrick"
    for relative in (
        "providers/comfyui_job.py",
        "providers/comfyui_preflight.py",
        "adapters/comfyui_workflow.py",
    ):
        for line in (root / relative).read_text(encoding="utf-8").splitlines():
            stripped = line.strip()
            if stripped.startswith("import ") or stripped.startswith("from "):
                assert "urllib" not in stripped
                assert "socket" not in stripped
                assert "requests" not in stripped
