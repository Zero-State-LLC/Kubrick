# Spec: video craft gates and targeted retake

**Date:** 2026-12-12
**Status:** Accepted by the owner task that requested the spec, the build, and the pull request
**Intent:** [`intent/2026-12-12-video-craft-gates/intent.md`](../../intent/2026-12-12-video-craft-gates/intent.md)

## Problem Statement

Kubrick can already refuse a spend for hold-list and board-image failures. It does not refuse a spend for the craft failures that show up after the credits are gone: an unmotivated camera-axis cross, a spoken line that is too dense for the clip, a provider input pair the model will reject, a room or prop that changes with no visible cause, or a hard cut that starts on the previous shot's tail. Retake routing recommends a next step. It does not keep a per-shot take lifecycle, so a re-roll cannot clear one shot and leave its siblings alone.

The board gate's `screen_dir_180` flag is a fixture boolean. It is not a vector check, and this spec does not replace it.

## Solution

Add pure checks behind the seams that already run before spend and before a packet is valid. Each check stays quiet until the plan declares the fields that engage it, or until the provider is Veo 3.1 or MiniMax H3. Engaged checks fail closed: missing or contradictory evidence is `NOT_COMPUTABLE` and blocks spend. A passing engaged check is recorded. A plan that never engages a check keeps the current payload.

Add a pure reducer for one shot's take. A board of shots applies an event to one id. Sibling objects are left in place.

No check reads pixels, calls a VLM, or opens a network connection.

## User Stories

1. As an operator, I want adjacent shots checked with a camera-axis cross product so an unmotivated side change is refused before spend.
2. As an operator, I want a corridor of 8 degrees around the axis so a camera that is still on the line is not called a cross.
3. As an operator, I want a spoken-word budget of at most 12 words per 10 seconds, with a per-contract rate, so a dense line is refused before spend.
4. As an operator, I want Veo 3.1 to reject `first_frame` combined with `reference_images`, with a structured code.
5. As an operator, I want MiniMax H3 to reject a reference video combined with first-frame or last-frame mode, with a structured code.
6. As an operator, I want one locked room and one lighting state per contact sheet.
7. As an operator, I want each shot on that sheet to pin focal length, camera height, and geographic light direction.
8. As an operator, I want a prop identity to persist until a shot declares a visible state-changing action.
9. As an operator, I want reference slots tagged `identity`, `room_plate`, and `camera_motion`, plus a four-angle character sheet (`front`, `quarter`, `profile`, `full_body`).
10. As an author, I want a non-blocking warning when prompt prose describes wardrobe that a `wardrobe_lock` already holds.
11. As an operator, I want a hard cut that starts from the previous tail to be refused, and a tail chain allowed only for a continuous move or a wipe or foreground mask.
12. As an operator, I want a clip extension refused unless the last frame is settled.
13. As a reviewer, I want a two-frame cut-seam contract for `[last trimmed frame of shot N | first trimmed frame of shot N+1]` with five yes/no answers: screen sides, active props, spawned objects, wardrobe, and shadow or color temperature.
14. As an operator, I want a shot take to move only through the transitions in the table below.
15. As an operator, I want a targeted re-roll to clear one shot's take state and leave every sibling shot untouched.
16. As an operator, I want trim metadata accepted only when the active core is from 1.8 to 3.5 seconds, inclusive.

## Shot-take state machine

### States

| State | Meaning |
|---|---|
| `PLANNED` | The shot has no take yet. Pre-render has not passed. |
| `PRE_RENDER_BLOCKED` | An engaged pre-render check refused the shot. |
| `READY` | Pre-render passed. Spend has not started. |
| `RENDERING` | A render was started. The reducer does not call a provider. |
| `CUT_SEAM_CHECK` | The render finished and the seam contract is open. |
| `KEPT` | The seam passed. |
| `RETAKE_REQUIRED` | The seam did not pass. |
| `TRIMMED` | An active core in the 1.8 to 3.5 second window was recorded. |
| `ABANDONED` | The shot will not be used. Terminal. |

### Events

`PRE_RENDER_FAIL`, `PRE_RENDER_PASS`, `REVISE`, `START_RENDER`, `RENDER_DONE`, `SEAM_PASS`, `SEAM_FAIL`, `TRIM`, `ABANDON`, `CLEAR_TAKE`.

`TRIM` carries `active_core_seconds`. Values outside 1.8 to 3.5, or a missing value, reject with `TRIM_WINDOW` and do not change state. `CLEAR_TAKE` is the targeted re-roll: it returns that shot to `PLANNED` and drops trim and diagnostic codes.

### Allowed transitions

| From | Event | To |
|---|---|---|
| `PLANNED` | `PRE_RENDER_FAIL` | `PRE_RENDER_BLOCKED` |
| `PLANNED` | `PRE_RENDER_PASS` | `READY` |
| `PRE_RENDER_BLOCKED` | `REVISE` | `PLANNED` |
| `READY` | `START_RENDER` | `RENDERING` |
| `RENDERING` | `RENDER_DONE` | `CUT_SEAM_CHECK` |
| `CUT_SEAM_CHECK` | `SEAM_PASS` | `KEPT` |
| `CUT_SEAM_CHECK` | `SEAM_FAIL` | `RETAKE_REQUIRED` |
| `KEPT` | `TRIM` | `TRIMMED` |
| `KEPT` | `ABANDON` | `ABANDONED` |
| `KEPT` | `CLEAR_TAKE` | `PLANNED` |
| `RETAKE_REQUIRED` | `TRIM` | `TRIMMED` |
| `RETAKE_REQUIRED` | `ABANDON` | `ABANDONED` |
| `RETAKE_REQUIRED` | `CLEAR_TAKE` | `PLANNED` |
| `TRIMMED` | `CLEAR_TAKE` | `PLANNED` |

Every other pair of state and event is rejected with `DISALLOWED_TRANSITION`. The shot is unchanged. `ABANDONED` has no exit.

```mermaid
stateDiagram-v2
  [*] --> PLANNED
  PLANNED --> PRE_RENDER_BLOCKED: PRE_RENDER_FAIL
  PLANNED --> READY: PRE_RENDER_PASS
  PRE_RENDER_BLOCKED --> PLANNED: REVISE
  READY --> RENDERING: START_RENDER
  RENDERING --> CUT_SEAM_CHECK: RENDER_DONE
  CUT_SEAM_CHECK --> KEPT: SEAM_PASS
  CUT_SEAM_CHECK --> RETAKE_REQUIRED: SEAM_FAIL
  KEPT --> TRIMMED: TRIM
  KEPT --> ABANDONED: ABANDON
  KEPT --> PLANNED: CLEAR_TAKE
  RETAKE_REQUIRED --> TRIMMED: TRIM
  RETAKE_REQUIRED --> ABANDONED: ABANDON
  RETAKE_REQUIRED --> PLANNED: CLEAR_TAKE
  TRIMMED --> PLANNED: CLEAR_TAKE
```

## Implementation Decisions

Modules stay pure. Callers own I/O. A check that is not engaged returns no diagnostics. An engaged check that lacks a required number, vector, duration, pin, or yes/no answer returns a blocking diagnostic and the aggregate status `NOT_COMPUTABLE`.

| Seam | Module | What it owns |
|---|---|---|
| Pre-render orchestrator | `src/kubrick/gates/pre_render.py` | Runs the engaged checks for the shots about to be paid. `video runbook` calls it after the Jev and board gates and before `spend_estimate`. A block returns `NOT_COMPUTABLE` and does not build a credit figure. |
| Axis | `src/kubrick/gates/craft_geometry.py` | 2D cross product of the action axis and the camera vector. Side is zero inside the corridor. Default corridor is 8 degrees, override `camera_axis_corridor_degrees`. A later shot with `motivated`, `axis_bridge`, or `axis_change: true` may cross. |
| Word budget | `src/kubrick/gates/craft_budget.py` | Spoken fields (`dialogue`, `speech`, `speech_lines`, `spoken`) always count when present, including a `{character, line}` mapping and `speech.lines`. Action text counts when the `word_budget` contract is present. Default rate is 12 words per 10 seconds. Same `clip_id` shares one budget. |
| Provider mutex | `src/kubrick/gates/provider_mutex.py` | `adapt` and the pre-render orchestrator. Codes `PROVIDER_MUTEX_VEO_FIRST_FRAME_REFERENCES` and `PROVIDER_MUTEX_MINIMAX_REF_VIDEO_FRAMES`. Other providers are not engaged. |
| Room, pins, props | `src/kubrick/plan/scene_lock.py` | Contact-sheet room and lighting. Per-shot pins. Prop identity. Storyboard `collect_prep` copies blocking rows into prep errors. The orchestrator blocks spend. |
| Reference slots | `src/kubrick/plan/reference_slots.py` | Role tags and the four-angle sheet. Same prep and spend path as scene lock. |
| Cut boundary | `src/kubrick/plan/cut_boundary.py` | An explicit tail chain is allowed only for a continuous move or a wipe or foreground mask. A missing or other transition does not allow it. Mid-motion extensions are refused. Existing `join: cut` rows stay quiet. |
| Wardrobe prose | `src/kubrick/prompts/prompt_guardrails.py` | `WARDROBE_REDESCRIBED` is a warning. It is not in `GUARDRAIL_BLOCKING`. It runs only when the frame sets `wardrobe_lock`. |
| Cut seam | `src/kubrick/qc/cut_seam.py` | Fixture yes/no answers. `video cut-qa` attaches the report when `cut_seams` is present and, on a failure, sets the cut-qa status to `NOT_COMPUTABLE`. It still does not run ffmpeg. |
| Take reducer | `src/kubrick/qc/retake_machine.py` | `reduce_shot` and `reduce_board`. No I/O. |

New frame keys are added to `KNOWN_FRAME_KEYS` so storyboard prep does not report them as unknown. They are not added to `FRAME_KEYS`, so they are not copied into symbolic state. `document_from_sources` copies `contact_sheets`, `reference_slots`, and `prop_invariants` into the adapter prep document. Those keys stay off `ROOT_KEYS`, so symbolic propagation does not copy them.

Diagnostic row: `code`, `message`, `shot`, `blocking`. The first blocking code is the payload `code`.

Axis input, per shot, under `camera_axis`: `camera` as `[x, y]`, plus `axis_a` and `axis_b`, or a document-level `action_axis`. Word input uses the spoken fields above. Mutex reads `first_frame` / `start_frame` / `startImage`, `reference_images`, `reference_video`, `last_frame`, and a first/last `mode`. Contact sheets live on `contact_sheets`. Slots live on `reference_slots`. Seam answers live on `cut_seams`.

Provider aliases: `veo-3.1`, `veo_3.1`, `Veo 3.1`, `minimax-h3`, `minimax_h3`, `MiniMax H3`.

## Testing Decisions

Tests live in `scripts/test_craft_gates.py`, `scripts/test_craft_seams.py`, and `scripts/test_retake_machine.py`. They import the library. They do not open a socket, a model, or an image.

- Every allowed reducer transition, including the trim window edges 1.8 and 3.5.
- Every other state/event pair rejected with `DISALLOWED_TRANSITION` and an unchanged shot.
- `TRIM_WINDOW` for a missing core and for 1.79 and 3.51. State unchanged.
- `CLEAR_TAKE` on one shot leaves the sibling object in place.
- Axis: opposite sides flag `AXIS_CROSS_UNMOTIVATED`; a camera inside 8 degrees does not; a motivated later shot does not; a missing vector and a zero-length axis are `NOT_COMPUTABLE`.
- Word budget: 12 words on 10 seconds passes; 13 fails; a custom rate is honored; a shared `clip_id` sums words and duration; spoken text with no duration is `NOT_COMPUTABLE`.
- Mutex: the two forbidden pairs fail closed; each input alone passes; `keyframe` is not engaged.
- Scene lock, pins, prop identity, reference slots, wardrobe warning, cut boundary, and the five seam answers, including a missing answer.
- `runbook` with an axis cross returns `NOT_COMPUTABLE` and has no `spend_estimate`.
- `runbook` with no craft fields stays `PROPOSED` and does not add a `pre_render` key.
- `adapt` records the Veo mutex code. `collect_prep` records a room-lock error. `cut_qa` records a failed seam and does not execute.

External behavior is the status, the code, and whether a credit figure or a sibling shot changed. Tests do not assert private helper names.

## Out of Scope

- ComfyUI provider adapter and its preflight gate.
- Audio QC, cue continuity, and pre-spend audio routing.
- Neuro-symbolic visual QA and symbolic interpretation evals.
- Replacing `screen_dir_180` or calling a detector.
- Pixel diff of the two seam frames. The contract is the five answers.
- A new `kubrick.py` intent, a `SKILL.md` rewrite, or a hub publish.
- Auto-applying a retake, a trim, or a corpus change.
- Live Veo or MiniMax calls. The mutex check is local.
