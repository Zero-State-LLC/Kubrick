# Intent

Status: implementation requested in the task that opened this change.
Merge still needs a human yes. This file is the intent record, not a
`SKILL.md` rewrite and not permission to spend or publish.

## Problem

Kubrick can prep dialogue cues and quote an ElevenLabs credit figure, and it
can score a picture take from fixtures. It has no deterministic audio take QC,
no diegetic audio-cue continuity check, and no audio render lifecycle that
keeps a paid provider behind a credit check and explicit consent. A rough cut
cannot stay on a zero-spend placeholder without inventing a provider call.

## Proposed outcome

- A pure audio take lifecycle, from `UNSCORED` through spec validation,
  pre-spend, paid approval or placeholder, and QC, ending in `PASSED`,
  `FAILED`, or `NOT_COMPUTABLE`.
- A local ffmpeg/ffprobe audio QC seam that reports `OBSERVED` loudness, true
  peak, clipping, silence, sample rate, and picture/audio duration drift, and
  fails closed when the probe or a required input is missing.
- Audio cue continuity for dialogue, foley, SFX, ambience, and music beds,
  including dialogue-clearance ducking of the music bed layer alone to
  -12 dB, that rejects an unexplained reset. The v4 delivery rule, a summed
  bed of music + SFX + ambience at least -15 dB under dialogue over the
  whole file, is recorded in the spec and is not scored by this check.
- Pre-spend routing: ElevenLabs is approved only with a finite credit figure
  and boolean consent, and still is not called. Local and procedural
  placeholders cost 0 credits.
- `video cues` stays a prep quote unless the plan sets `audio_spend`. That
  block uses the same router.

Out of scope: ComfyUI, voice cloning, game-engine audio unlock, Scenario MCP,
live paid API calls, `SKILL.md` changes, `references/` writes, and official
hub publish.

## Affected users / systems

Hermes operators preparing dialogue and rough-cut audio. CI tests under
`scripts/`. The hub mirror, because root payload files change. The cue sheet
in `src/kubrick/providers/video_cues.py` only when `audio_spend` is present.

## Constraints / non-goals

- Fail closed. Weak or contradictory evidence is `NOT_COMPUTABLE`.
- Local outputs that were computed stay `PROPOSED` until a human promotes them.
- Do not call ElevenLabs, Keyframe, or any other paid API.
- Do not add a CLI intent or a deploy/pin workflow.
- Do not rewrite `SKILL.md`.
- Do not write into `references/` during this work.
- Pattern evolution stays proposal-only.
- Consent is the boolean `true` only. The string `"true"` is not consent.
- A missing credit figure is `NOT_COMPUTABLE`, not 0, on a paid route.
- Placeholder routes are the only path that records 0 credits.
- `DIALOGUE_DUCK_DB` (-12) is the music bed layer alone. Do not retune that
  check to the v4 whole-file sum of -15 dB (music + SFX + ambience under
  dialogue).

## Open questions

None that block this change. Whether a later command may submit an already
approved render is a separate, owner-gated spend decision. This change does
not add that command.

## Verified / assumed claims

- **Verified:** facts checked in this repo.
- **Assumed:** none that this change treats as verified.

| Claim | Label | Basis |
|---|---|---|
| Full take QC runs ffmpeg only through an injected runner and does not import subprocess | `OBSERVED` | `src/kubrick/qc/take_qc.py` |
| Dialogue cue sheets quote ElevenLabs from fixtures and do not call the API | `OBSERVED` | `src/kubrick/providers/video_cues.py` |
| Storyboard continuity fails closed without a frame id and rejects an unexplained reset | `OBSERVED` | `src/kubrick/qc/compare_frame_state.py`, `SKILL.md` |
| The ducked mix variant sets music under dialogue to -12 dB | `OBSERVED` | `MIX_VARIANTS` in `video_cues.py` |
| A missing spend figure is `NOT_COMPUTABLE`, not 0 | `OBSERVED` | `src/kubrick/plan/spend_plan.py`, `docs/runbook-spend-safety.md` |
| Local media probes refuse files over 512 MiB | `OBSERVED` | `src/kubrick/qc/local_media.py` |

## Author / date

- Author: Cursor cloud agent (task request)
- Date: 2026-12-12
