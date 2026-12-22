# ComfyUI provider adapter

Status: accepted with the operator request on 2026-12-12.
Intent: [intent/2026-12-12-comfyui-provider/intent.md](../../intent/2026-12-12-comfyui-provider/intent.md).

## Problem Statement

Kubrick can turn a neutral adapter packet into Flux, SD3, Midjourney, Grok Imagine, and Keyframe syntax. It cannot hand a filmmaker a deterministic ComfyUI API-format workflow, and it has no gate that checks a ComfyUI endpoint before a job is allowed to sit in a queue. A local or cloud run that skips endpoint, route, model, LoRA, or node evidence will drift. Weak evidence has to fail closed.

## Solution

Add `comfyui` beside the existing adapt providers. The adapter emits one API-format graph per frame and keeps Kubrick's continuity, identity, ownership, object, geometry, residue, and prompt-guardrail checks. A pure reducer owns the render-job lifecycle. A preflight function, fed by an injected probe, is the only way a job reaches `QUEUED`. This change stops there. It does not submit the graph, render frames, or open a socket.

Creative output stays `PROPOSED`. The lifecycle name `ACCEPTED` is a reducer state for a future executor. `prepare_queue` never emits it.

This is a two-way door. The provider is additive. There is no ledger migration, no corpus write, and no stored media to rewrite. Removing `comfyui` later leaves existing films untouched.

## User Stories

1. As a filmmaker, I can adapt a valid neutral packet with `--provider comfyui` and receive one deterministic API-format workflow per frame, with the same continuity, identity, ownership, geometry, residue, and negative constraints the other image adapters keep.
2. As a filmmaker, I can run that adapt step twice on the same packet and get the same workflow, while the neutral packet stays unchanged.
3. As a filmmaker, I get a structured invalid packet, and no workflow, when the checkpoint name, frame size, seed, LoRA list, or filename prefix is missing or illegal.
4. As a filmmaker, I cannot queue a job when the endpoint, route, model, LoRA, or node evidence is missing or contradictory. Unreachable or incomplete evidence is `NOT_COMPUTABLE`. A known mismatch is `PREFLIGHT_FAILED`.
5. As a filmmaker, a blocking prompt guardrail stops the queue and does not contact the endpoint. A guardrail warning is reported and the job can still queue.
6. As an operator, I can move a render job only through the allowed transitions below. Any other pair leaves the state where it is and returns `DISALLOWED_TRANSITION`.
7. As an operator, I can ask for a ComfyUI image adapt, and a video adapt for `comfyui` fails closed because the provider declares image only.

## Render-job state machine

### States

`IDLE`, `PREFLIGHTING`, `QUEUED`, `RENDERING`, `QA_PENDING`, `ACCEPTED`, `REJECTED`, `FAILED`, `CANCELLED`.

`ACCEPTED`, `REJECTED`, `FAILED`, and `CANCELLED` are terminal.

### Events

`start_preflight`, `preflight_passed`, `preflight_failed`, `start_render`, `queue_failed`, `render_completed`, `render_failed`, `qa_accepted`, `qa_rejected`, `qa_failed`, `cancel`.

An unknown state returns `UNKNOWN_STATE`. A known state with an unknown event returns `UNKNOWN_EVENT`. In both cases the passed state is kept.

### Allowed transitions

| From | Event | To |
|---|---|---|
| `IDLE` | `start_preflight` | `PREFLIGHTING` |
| `IDLE` | `cancel` | `CANCELLED` |
| `PREFLIGHTING` | `preflight_passed` | `QUEUED` |
| `PREFLIGHTING` | `preflight_failed` | `FAILED` |
| `PREFLIGHTING` | `cancel` | `CANCELLED` |
| `QUEUED` | `start_render` | `RENDERING` |
| `QUEUED` | `queue_failed` | `FAILED` |
| `QUEUED` | `cancel` | `CANCELLED` |
| `RENDERING` | `render_completed` | `QA_PENDING` |
| `RENDERING` | `render_failed` | `FAILED` |
| `RENDERING` | `cancel` | `CANCELLED` |
| `QA_PENDING` | `qa_accepted` | `ACCEPTED` |
| `QA_PENDING` | `qa_rejected` | `REJECTED` |
| `QA_PENDING` | `qa_failed` | `FAILED` |
| `QA_PENDING` | `cancel` | `CANCELLED` |

Every other pair of these states and events is refused. `IDLE` cannot jump to `QUEUED`.

```mermaid
stateDiagram-v2
  [*] --> IDLE
  IDLE --> PREFLIGHTING: start_preflight
  IDLE --> CANCELLED: cancel
  PREFLIGHTING --> QUEUED: preflight_passed
  PREFLIGHTING --> FAILED: preflight_failed
  PREFLIGHTING --> CANCELLED: cancel
  QUEUED --> RENDERING: start_render
  QUEUED --> FAILED: queue_failed
  QUEUED --> CANCELLED: cancel
  RENDERING --> QA_PENDING: render_completed
  RENDERING --> FAILED: render_failed
  RENDERING --> CANCELLED: cancel
  QA_PENDING --> ACCEPTED: qa_accepted
  QA_PENDING --> REJECTED: qa_rejected
  QA_PENDING --> FAILED: qa_failed
  QA_PENDING --> CANCELLED: cancel
```

## Implementation Decisions

1. The reducer lives in `src/kubrick/providers/comfyui_job.py`. Its public function is `transition(state, event)`. It has no I/O. The table above is the whole lifecycle.
2. The workflow builder lives in `src/kubrick/adapters/comfyui_workflow.py`. `adapt_provider.adapt(..., "comfyui")` is the existing adapter seam. The builder runs after the private-field scrub, so a scrubbed prompt cannot leak into the graph. An illegal frame gets `identity_lock: true` and no `workflow` key.
3. Node ids are stable. `1` loads the checkpoint. `2` and `3` encode the positive and negative prompts. `4` is the empty latent. `5` samples. `6` decodes. `7` saves. Declared LoRAs are `LoraLoader` nodes `8`, `9`, ... in list order, and the sampler reads the last one. The VAE link stays on the checkpoint. Denoise is `1.0` and batch size is `1`. This packet is a text-to-image graph.
4. Frame size comes from `width` and `height` together, or from a declared aspect: `16:9` is 1280x720, `9:16` is 720x1280, `1:1` is 1024x1024, `4:3` is 1024x768, `3:2` is 1216x832, `21:9` is 1536x640. Each side must be a positive multiple of 8 and at most 8192. Defaults when those keys are absent: seed `0`, steps `20`, cfg `7.0`, sampler `euler`, scheduler `normal`, filename prefix `kubrick`. The checkpoint name is required. Names are single tokens, so a path cannot stand in for a file name.
5. Preflight lives in `src/kubrick/providers/comfyui_preflight.py`. `prepare_queue(packet, request, probe)` starts at `IDLE`, applies `start_preflight`, then stops at `QUEUED` or `FAILED`. Order: packet validity, blocking prompt guardrails, workflow presence, unique frame ids, then the probe. A repeated frame id is `NOT_COMPUTABLE` (`DUPLICATE_FRAME_ID`) and does not contact the probe. The first failing class wins. A refused job's returned packet has no `workflow` key. `route` is `local` or `cloud` only on `QUEUED`. Kubrick does not infer the route from the URL.
6. The probe is the network boundary. `preflight` calls `probe.inspect(endpoint)` and reads `reachable`, `route`, `models`, `loras`, and `nodes`. `route` must be the string `local` or `cloud`. Any other type, including a list, is `NOT_COMPUTABLE` (`ROUTE_UNKNOWN`) and does not raise. A missing key is incomplete evidence (`NOT_COMPUTABLE`), which is different from an empty list (the endpoint reported none, so a required name is `PREFLIGHT_FAILED`). One preflight failure lists every missing model, then every missing LoRA, then every missing node. Workflow class types, the checkpoint, and declared LoRAs are required even when the request lists are empty. Extra names on the request are required too.
7. `comfyui` is registered on the existing surfaces: `PROVIDERS`, provider capabilities (a copy of the Flux image contract: image true, video false, negatives effective), compile `--provider`, `kubrick.manifest.yaml`, and `SKILL.md`. The receipt identity for `comfyui` hashes `adapt_provider.py` plus the three new modules. `references/` stays unchanged, because ordinary work does not write there. `SKILL.md` names the provider so the CLI behavior is in the runtime contract. Audio modules stay untouched.

## Testing Decisions

Tests call public functions and the adapt CLI. They do not assert private helpers.

- `scripts/test_comfyui_job.py` runs every allowed pair and every refused pair in the state/event matrix, plus unknown state, unknown event, and non-string inputs.
- `scripts/test_comfyui_adapter.py` checks the emitted graph, repeated calls, illegal parameters, private-text scrubbing, cross-provider refusal, image-only capability, the image surface, the CLI, and the receipt identity.
- `scripts/test_comfyui_preflight.py` uses a recording probe. It covers a ready queue, route mismatch (including a loopback URL whose probe says cloud), unreachable and incomplete probes, a non-string probe route, missing models, LoRAs, and nodes, malformed request lists, a repeated frame id, distinct frame ids, a blocking guardrail, a warning that still queues, and an adapter exception.
- `scripts/test_adapter_preservation.py` includes `comfyui` in the existing preservation loop. The fixture frame carries `ckpt_name` so the packet can be valid.
- No test starts a ComfyUI server. The new modules do not import a network client.

## Out of Scope

- Audio QC, audio cue continuity, and ElevenLabs or FFmpeg audio adapters. Those stay in a separate change.
- An external ComfyUI MCP server, pose-control skills, and CUDA-only engines.
- Submitting, rendering, polling, or cancelling a live ComfyUI job. Events after `QUEUED` exist so a later executor cannot invent transitions. This change does not apply them in production code.
- Sampler and scheduler catalogs. Those strings are copied when they are single tokens. The probe checks node classes, not widget enums.
- Image-to-image, ControlNet graphs, and video graphs. Denoise stays `1.0`.
- Edits under `references/`.
- A product version bump. The product stays 0.27.15.
