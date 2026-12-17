# Audio take QC, cue continuity, and pre-spend routing

**Date:** 2026-12-12
**Status:** Proposed
**Intent:** [`../../intent/2026-12-12-audio-take-qc/intent.md`](../../intent/2026-12-12-audio-take-qc/intent.md)

## Problem Statement

Kubrick can quote a dialogue cue sheet and score a picture take, but it cannot
check a finished audio take against a shot contract, carry diegetic sound
across beats, or decide whether a paid audio render is allowed. Operators need
those checks before any credit is spent. A missing probe, a missing file, or a
missing consent must fail closed as `NOT_COMPUTABLE`. A rough cut must be able
to use a zero-spend placeholder instead of a paid provider.

The picture take QC seam (`src/kubrick/qc/take_qc.py`) already refuses to run
ffmpeg unless the caller supplies a runner. The cue sheet
(`src/kubrick/providers/video_cues.py`) already prices ElevenLabs from fixtures
and does not call the API. Storyboard continuity
(`src/kubrick/qc/compare_frame_state.py`) already rejects an unexplained reset.
This spec adds the audio counterparts behind those seams.

## Solution

Four deep modules, one optional hook:

1. `src/kubrick/qc/audio_take_lifecycle.py` is a pure reducer. It is the only
   place that knows which audio lifecycle moves are legal.
2. `src/kubrick/qc/audio_probe.py` is the ffmpeg and ffprobe probe.
   `src/kubrick/qc/audio_take_qc.py` turns a shot contract and those
   measurements into an `OBSERVED` QC report and re-exports `measure_audio`.
   Tests pass a fake runner. Neither module opens a network connection.
3. `src/kubrick/plan/audio_cue_continuity.py` walks storyboard beats and
   rejects an unexplained reset or a dialogue-clearance miss on the music
   bed layer alone (-12 dB). It does not score the v4 whole-file sum.
4. `src/kubrick/gates/audio_pre_spend.py` routes a render request through the
   reducer. Paid approval does not submit a job.

`video cues` is unchanged unless the plan sets `audio_spend`. When that block
is present, the cue sheet asks the router before it returns a successful
credit figure. A refusal is `NOT_COMPUTABLE` and `executes: false`.

Computed reports stay `PROPOSED`. `PASSED` and `FAILED` are lifecycle states
on that report, not a promotion to canonical authority.

## User Stories

1. As an operator, I can move an audio take only along the allowed lifecycle, so a render cannot skip spec validation, the pre-spend check, or QC.
2. As an operator, a transition the lifecycle does not allow leaves the state unchanged and records `DISALLOWED_TRANSITION`.
3. As an operator, paid approval happens only when `consent` is the boolean `true`, `credit_check` is the string `pass`, and `estimate_ok` is the boolean `true`.
4. As an operator, I can measure a local take and read `OBSERVED` integrated LUFS, true peak, clipping, silence, sample rate, and audio versus picture duration drift.
5. As an operator, a missing ffmpeg or ffprobe, a missing input, a failed probe, or a missing measurement the contract needs is `NOT_COMPUTABLE` and is not stored as a pass.
6. As an operator, diegetic cues (dialogue, foley, SFX, ambience, music bed) carry across beats, and an unexplained reset is rejected.
7. As an operator, dialogue against a music bed is cleared only when that music bed layer alone is ducked to at least the existing mix floor of -12 dB. The v4 delivery rule is separate: the summed added bed (music + SFX + ambience) stays at least -15 dB under dialogue over the whole file. This check does not score that sum.
8. As an operator, a malformed cue document is `NOT_COMPUTABLE` rather than a silent pass.
9. As an operator, I can approve an ElevenLabs render only after the credit figure and explicit consent, and that approval does not call ElevenLabs.
10. As an operator, I can select a `local_placeholder` or `procedural` asset with 0 credits and no network call.
11. As an operator, a cue sheet that sets `audio_spend` uses this router. Without that block, the cue sheet stays the prep quote it is today.

## Lifecycle

### States

| State | Meaning |
|---|---|
| `UNSCORED` | No contract has been accepted. |
| `SPEC_VALIDATED` | The request has a shot id and a known provider. |
| `PRE_SPEND_CHECK` | The next event must choose paid approval, a placeholder, or a denial. |
| `APPROVED_FOR_RENDER` | Consent, credit check, and a finite estimate passed. Nothing has been submitted. |
| `PLACEHOLDER_ONLY` | Zero-spend local or procedural placeholder. |
| `QC_RUNNING` | A probe or a fixture measurement is being judged. |
| `PASSED` | The contract held. The report authority stays `PROPOSED`. |
| `FAILED` | The probe was computable and at least one contract check failed. Authority stays `PROPOSED`. |
| `NOT_COMPUTABLE` | Evidence is missing, contradictory, or the paid route was denied. Terminal. |

`PASSED`, `FAILED`, and `NOT_COMPUTABLE` are terminal. No event leaves them.

### Events

| Event | Meaning |
|---|---|
| `VALIDATE_SPEC` | Accept the shot contract and provider. |
| `REJECT_SPEC` | The contract or provider cannot be judged. |
| `REQUEST_PRE_SPEND` | Enter the spend decision. |
| `APPROVE_PAID` | Ask to approve a paid provider. |
| `SELECT_PLACEHOLDER` | Choose a zero-spend placeholder. |
| `DENY_PAID` | Close a paid request that must not render. |
| `START_QC` | Begin QC from an approved render or a placeholder. |
| `RECORD_PASS` | Record a clean QC result. |
| `RECORD_FAIL` | Record one or more contract defects. |
| `RECORD_NOT_COMPUTABLE` | The probe or a required measurement is missing. |

### Guard on `APPROVE_PAID`

The structural edge below is not enough. The reducer accepts `APPROVE_PAID`
only when the context has all three:

- `consent` is the boolean `true` (the string `"true"`, `1`, and `"yes"` fail)
- `credit_check` is the string `pass`
- `estimate_ok` is the boolean `true`

Any other context leaves the state on `PRE_SPEND_CHECK` with code
`PRE_SPEND_REFUSED`. The router then sends `DENY_PAID`, so a refused paid
request does not sit open. The router sets `estimate_ok` only for a finite
credit figure greater than or equal to 0 that is within `cap_credits` when a
cap is present.

### Allowed transitions

| From | Event | To |
|---|---|---|
| `UNSCORED` | `VALIDATE_SPEC` | `SPEC_VALIDATED` |
| `UNSCORED` | `REJECT_SPEC` | `NOT_COMPUTABLE` |
| `SPEC_VALIDATED` | `REQUEST_PRE_SPEND` | `PRE_SPEND_CHECK` |
| `SPEC_VALIDATED` | `REJECT_SPEC` | `NOT_COMPUTABLE` |
| `PRE_SPEND_CHECK` | `APPROVE_PAID` | `APPROVED_FOR_RENDER` |
| `PRE_SPEND_CHECK` | `SELECT_PLACEHOLDER` | `PLACEHOLDER_ONLY` |
| `PRE_SPEND_CHECK` | `DENY_PAID` | `NOT_COMPUTABLE` |
| `APPROVED_FOR_RENDER` | `START_QC` | `QC_RUNNING` |
| `PLACEHOLDER_ONLY` | `START_QC` | `QC_RUNNING` |
| `QC_RUNNING` | `RECORD_PASS` | `PASSED` |
| `QC_RUNNING` | `RECORD_FAIL` | `FAILED` |
| `QC_RUNNING` | `RECORD_NOT_COMPUTABLE` | `NOT_COMPUTABLE` |

Every other pair of a known state and a known event is
`DISALLOWED_TRANSITION`. The state does not change.

An unknown state becomes `NOT_COMPUTABLE` with `UNKNOWN_STATE` and is not
accepted. An unknown event on a known state stays put with `UNKNOWN_EVENT`.

```mermaid
stateDiagram-v2
    [*] --> UNSCORED
    UNSCORED --> SPEC_VALIDATED: VALIDATE_SPEC
    UNSCORED --> NOT_COMPUTABLE: REJECT_SPEC
    SPEC_VALIDATED --> PRE_SPEND_CHECK: REQUEST_PRE_SPEND
    SPEC_VALIDATED --> NOT_COMPUTABLE: REJECT_SPEC
    PRE_SPEND_CHECK --> APPROVED_FOR_RENDER: APPROVE_PAID
    PRE_SPEND_CHECK --> PLACEHOLDER_ONLY: SELECT_PLACEHOLDER
    PRE_SPEND_CHECK --> NOT_COMPUTABLE: DENY_PAID
    APPROVED_FOR_RENDER --> QC_RUNNING: START_QC
    PLACEHOLDER_ONLY --> QC_RUNNING: START_QC
    QC_RUNNING --> PASSED: RECORD_PASS
    QC_RUNNING --> FAILED: RECORD_FAIL
    QC_RUNNING --> NOT_COMPUTABLE: RECORD_NOT_COMPUTABLE
```

`APPROVE_PAID` in the diagram is the guarded edge. Without the guard, the
reducer does not take it.

## Implementation Decisions

- The reducer is the deep module. The QC scorer and the pre-spend router send
  events. They do not keep a second copy of the table.
- QC starts only from `APPROVED_FOR_RENDER`, `PLACEHOLDER_ONLY`, or an already
  running `QC_RUNNING`. Any other start is `NOT_COMPUTABLE` with
  `DISALLOWED_TRANSITION`, and the lifecycle state stays where it was.
- A passing or failing QC report uses status `PROPOSED` and puts `PASSED` or
  `FAILED` on `lifecycle`. Status `NOT_COMPUTABLE` is only for a judgment that
  could not be made. This matches the picture take QC rule that local output
  stays `PROPOSED`.
- The probe seam matches picture QC and lives in `audio_probe.py`.
  `measure_audio` takes a runner. The default runner is the only
  `subprocess` caller. It uses an argument list, a 45 second timeout, and
  the 512 MiB local-file ceiling from `src/kubrick/qc/local_media.py`. A
  caller-supplied runner is used as-is so tests never need the binary.
  When no runner is supplied, missing `ffmpeg` or `ffprobe`, or a path
  that is not a local file, returns `NOT_COMPUTABLE` and does not execute
  a command.
- Probe order is ffprobe, then `loudnorm`, then `silencedetect`. The first
  non-zero exit fails closed and later commands are not run. Integrated LUFS
  is `input_i`. True peak is `input_tp`. A non-finite loudnorm value is
  `NOT_COMPUTABLE`.
- The shot contract opts into checks by naming them. A contract with a shot
  id and no checks is `CONTRACT_EMPTY`, not a pass. A named numeric field
  that is not a finite number, including `integrated_lufs`, is
  `CONTRACT_INVALID`. A check whose measurement is missing is
  `MEASUREMENT_MISSING`, not a pass.
- LUFS passes when the absolute difference from `integrated_lufs` is less than
  or equal to `lufs_tolerance`. When the target is set and the tolerance is
  omitted, the tolerance is 1.0 LU. True peak passes when it is less than or
  equal to `true_peak_dbtp_max`. Clipping is true peak greater than or equal
  to 0, or `clipping_samples` greater than 0, and only when
  `clipping_forbidden` is true. Sample rate must match exactly. A silence span
  longer than `max_silence_seconds` is `SILENCE_ANOMALY`. An omitted
  `silence_spans` key is `MEASUREMENT_MISSING`. An explicit empty list is an
  observed stretch with no silence. Duration drift uses
  the video stream duration when the probe observed one, otherwise
  `shot_duration_seconds`.
- Cue continuity reads `beats`, or `frames` when `beats` is absent. Both keys
  together are `NOT_COMPUTABLE`. A missing beat id, an unknown kind or state,
  a duplicate cue id, or a declared change that contradicts the delta is
  `NOT_COMPUTABLE`. An unexplained persisted reset or a clearance miss on a
  well-formed document is `INVALID`, the same status vocabulary as
  `compare_frame_state`.
- Ambience and music beds persist. Dialogue, foley, and SFX do not, unless
  the cue sets `persist` to a boolean. The first beat establishes the set.
  Later beats must declare `start`, `stop`, `duck`, `unduck`, or `replace`
  for every persisted entrance, exit, and state change. Omitting the
  `audio_cues` key inherits the persisted set. An empty list drops it, which
  is a reset unless each dropped cue is present with `declared_change: stop`.
- Dialogue clearance in this seam is the music bed layer alone. It uses
  the ducked mix variant already shipped in `video_cues.MIX_VARIANTS`:
  music under dialogue at -12 dB. A `music_bed` in `playing` while dialogue
  is `playing` fails `DIALOGUE_CLEARANCE`. A ducked bed passes. A ducked bed
  that also sets `clearance.duck_db` must be at or below -12. Ambience and
  SFX are not music beds and are not ducked by this rule. The v4 delivery
  rule is a whole-file constraint this seam does not score: the summed
  added bed (music + SFX + ambience) stays at least -15 dB under dialogue
  for the entire file.
- Paid providers are `elevenlabs` only. Zero-spend providers are
  `local_placeholder` (procedural silence descriptor) and `procedural`
  (procedural tone descriptor). Any other provider is `UNKNOWN_PROVIDER`.
  The placeholder is a descriptor, not a rendered file and not a provider
  call.
- On a paid route, a missing, negative, or non-finite estimate is
  `CREDITS_NOT_COMPUTABLE` and the recorded credits are null, not 0. A figure
  above `cap_credits` is `CAP_EXCEEDED`. An unusable cap is
  `CAP_NOT_COMPUTABLE`. Placeholder routes record 0 credits and ignore a
  stray estimate.
- `route_elevenlabs` maps the existing fixture estimate (`total_credits`,
  `cap_credits`) onto `route_audio`. It does not import a client.

## Testing Decisions

Tests live in `scripts/test_audio_*.py` and call the public functions. They
do not spend credits and do not require a network.

- The lifecycle test lists every allowed triple itself and asserts the reducer
  takes it. It also rejects every other known pair, plus the paid guard, an
  unknown state, and an unknown event.
- QC tests use fixture measurements for each defect and for a clean take.
  Probe tests feed recorded ffprobe JSON, loudnorm JSON, and silencedetect
  text through a fake runner and assert the source path is one argument, not
  a shell string. One test runs local ffmpeg on a generated tone when the
  binary is present, and skips when it is not. The `measured-media` job
  installs ffmpeg and runs `scripts/test_audio_take_qc.py`. That job fails
  if the tone test is skipped. The `build` job does not install ffmpeg, so
  the skip stays there.
- Continuity tests assert `VALID`, `INVALID`, or `NOT_COMPUTABLE` and the
  error code on small beat lists, including inheritance, one-shot foley, and
  the -12 dB music-bed duck floor. They do not score the v4 whole-file sum
  of music, SFX, and ambience at -15 dB under dialogue.
- Router tests assert lifecycle, a null credit figure when a paid estimate is
  missing, boolean consent, `live_call: false`, and that approving a render
  does not construct a socket.
- A cue-sheet test shows that omitting `audio_spend` adds no `audio_route`,
  and that a refused `audio_spend` returns `NOT_COMPUTABLE` without an
  `elevenlabs_estimate`.

## Out of Scope

- ComfyUI visual workflows and any ComfyUI preflight gate.
- Voice cloning and any consent flow for a cloned voice.
- Game-engine or Three.js audio unlock.
- Scenario MCP, or any other paid provider besides the ElevenLabs quote shape
  already used by the cue sheet.
- A live ElevenLabs, Keyframe, or Jev HTTP call, including in CI.
- A new `kubrick` CLI intent, a deploy workflow, or a pin workflow.
- Changes to `SKILL.md` or writes into `references/`.
- Promoting a `PROPOSED` QC report to canonical authority.
- Scoring the v4 whole-file summed bed. That delivery rule is stated so the
  -12 dB music-bed check is not read as the sum. This spec does not add a
  measurement of music + SFX + ambience at -15 dB under dialogue.
- Submitting an approved render. Approval means the gate would allow a later
  owner-gated submit. This spec does not add that submit.
