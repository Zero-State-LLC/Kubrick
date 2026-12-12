# Intent for a ComfyUI provider adapter

Status: accepted by the operator in the task on 2026-12-12 that asked for the spec, the implementation, and an unmerged pull request.

## Problem

Kubrick adapts a neutral packet to Flux, SD3, Midjourney, Grok Imagine, and Keyframe. It cannot emit a deterministic ComfyUI API-format workflow, and it cannot refuse a local or cloud ComfyUI queue when endpoint, route, model, LoRA, or node evidence is missing.

## Proposed outcome

1. Add `comfyui` on the existing adapt surface. The packet keeps continuity, identity, ownership, geometry, residue, and prompt guardrails, and it carries one API-format graph per frame.
2. Add a pure render-job reducer with an explicit allowed-transition table.
3. Add a preflight gate that uses an injected probe and stops at `QUEUED` or `FAILED`. Missing evidence is `NOT_COMPUTABLE`. A known mismatch is `PREFLIGHT_FAILED`.
4. Cover the transition matrix and the gate with tests that do not start a ComfyUI server.

Audio QC, audio cue continuity, and ElevenLabs or FFmpeg audio adapters stay in a separate change. An external MCP server, pose-control skills, and CUDA-only engines stay out. `prepare_queue` does not render.

The accepted spec is [docs/specs/2026-12-12-comfyui-provider.md](../../docs/specs/2026-12-12-comfyui-provider.md).

## Affected users / systems

Hermes filmmakers using `adapt` and `compile --provider`. Owners include the provider adapter, provider capabilities, compile's provider list, the manifest, `SKILL.md`, and the hub mirror. Audio modules are not owners of this change.

## Constraints / non-goals

Fail closed. Local outputs stay `PROPOSED`. Do not write `references/`. Do not add a deploy or pin workflow. Do not bump the product version past 0.27.15. Do not submit work to a live ComfyUI server. Publishing, Forge promotion, license changes, and spend stay owner-gated.

`SKILL.md` gains the provider name because the runtime contract lists adapter providers. That is a one-line contract addition, not a rewrite of the skill.

## Open questions

None that block this change. Sampler widget catalogs and a live executor remain for a later intent. The operator decides when a real endpoint may be contacted.

## Verified / assumed claims

| Claim | Label | Basis |
|---|---|---|
| Before this change, `adapt_provider.py --help` offered flux, generic, grok-imagine, keyframe, midjourney, and sd3. | OBSERVED | Help text on this checkout before the edit. |
| ComfyUI's prompt API is a JSON object of node id to `class_type` and `inputs`, with links as `[node_id, output_index]`. | INFERRED | Public ComfyUI API shape used by the audited skills. This repo does not call a server to re-check it. |
| A loopback URL is not proof of a local route. | INFERRED | The gate trusts the probe's `route` field. |
| Audio work can land in a separate pull request without editing these modules. | INFERRED | This change does not touch audio modules. |

## Author / date

Cursor cloud agent, at the operator's request, 2026-12-12.
