# Intent

Status: accepted by the requesting owner in the task on 2026-12-12. The task asks for the spec, the implementation, and a pull request. It does not ask to merge.

## Problem

Video generation spends credits on clips that break basic craft: an unmotivated 180-degree axis cross, a spoken line too dense for the clip, a provider input combination the model rejects, a room or prop that changes with no visible cause, a hard cut that starts from the previous tail, and a retake that resets sibling shots.

## Proposed outcome

Deterministic, local checks run before spend and before a provider packet is treated as valid. A pure shot-take reducer supports a targeted retake of one shot. The spec is `docs/specs/2026-12-12-video-craft-gates.md`. No model, network, or pixel call is added.

Out of scope: ComfyUI, audio QC and cue routing, symbolic-eval modules, `SKILL.md` rewrites, hub publish, and merging.

## Affected users / systems

Operators running `video runbook`, `adapt`, storyboard prep, and cut QA. CI tests under `scripts/`. The hub mirror after sync.

## Constraints / non-goals

Fail closed on weak or contradictory evidence for a check the plan engaged. Plans that do not declare the new fields keep today's path. Do not write `references/`. Do not add a CLI intent. Do not auto-apply a retake or a corpus change. Local outputs stay PROPOSED until a person promotes them. The retake reducer never calls a provider.

## Open questions

None for this change. The corridor is 8 degrees. The default spoken budget is 12 words per 10 seconds. The active-core trim window is 1.8 to 3.5 seconds. Each value is overridable only where the spec says so.

## Verified / assumed claims

| Claim | Label | Basis |
|---|---|---|
| Prompt guardrails, the video runbook, adapt, storyboard prep, and cut QA are the live seams | OBSERVED | `src/kubrick/prompts/prompt_guardrails.py`, `src/kubrick/providers/video_runbook.py`, `src/kubrick/adapters/adapt_provider.py`, `src/kubrick/plan/shot_plan.py`, `src/kubrick/qc/video_cut_qa.py` |
| `screen_dir_180` is a fixture boolean on the board gate, not a vector cross product | OBSERVED | `src/kubrick/gates/board_qc.py` |
| Veo 3.1 and MiniMax H3 mutex rules are not implemented | OBSERVED | Provider table in `provider_capabilities.py` has no such codes |
| A parallel ComfyUI, audio, or symbolic-eval change is in this tree | NOT_COMPUTABLE | Those modules are not in this checkout; this change does not add them |

## Author / date

Grok, for the owner task. 2026-12-12.
