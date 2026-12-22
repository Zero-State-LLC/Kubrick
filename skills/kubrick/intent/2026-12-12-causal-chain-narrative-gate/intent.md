# Intent

Status: accepted for implementation by the operator request on 2026-12-12.
Spec: [`docs/specs/2026-12-12-causal-chain-narrative-gate.md`](../../docs/specs/2026-12-12-causal-chain-narrative-gate.md).

## Problem

A storyboard can move from beat to beat by simple succession. Kubrick already
asks for dramatic causality, but nothing checks that each adjacent beat is
THEREFORE or BUT, that the chain does not run three consequences or three
reversals in a row, or that a label still reads as a cause after the label
is hidden.

## Proposed outcome

An opt-in causal-chain gate. Plans that do not declare causal fields keep
their current behavior. Plans that do declare them fail closed on a missing
connector, on `AND_THEN`, on a flat or whiplash cadence, on a state reference
that does not resolve, on a cut seam that fights the connector, and on a
THEREFORE or BUT that a hint-free reader classifies as `AND_THEN`.

The check is a pure reducer. `PASSED` stays `PROPOSED`. The gate does not
promote anything to Continuity Forge.

Out of scope: rewriting `SKILL.md`, a new Hermes intent, provider calls,
changes under `providers/comfyui_*`, `qc/audio_*`, `plan/audio_*`,
`gates/audio_*`, `gates/craft_*`, `gates/pre_render.py`, `qc/cut_seam.py`,
`qc/retake_machine.py`, or `symbolic_eval/`, and any edit to
`audit_symbolic_structure` or `audit_anti_slop`.

## Affected users / systems

Hermes operators who opt in by declaring causal fields. The hub mirror gains
the new modules through the existing sync. CI runs the new unit tests with
the rest of the suite.

## Constraints / non-goals

- Fail closed. Wrong types and contradictions are `NOT_COMPUTABLE` or an
  explicit code. They are not a pass.
- Validate field types before set or dict membership.
- No em dashes in the new docs or comments.
- Root is the source of truth. `skills/kubrick/` is regenerated.
- No secrets, no writes into `references/`, no deploy or pin workflow.
- Montage groups are the only connector exemption, and only when two
  adjacent beats share one non-empty id.

## Open questions

None. The operator request fixed the connector set, the cadence of three,
the montage exemption, the state and seam checks, and the blind-read code
for `AND_THEN`. The spec records the closed marker list and the extra
`BLIND_TYPE_MISMATCH` code for a THEREFORE that reads as BUT, or the reverse.

## Verified / assumed claims

| Claim | Label | Basis |
|---|---|---|
| Main has no THEREFORE / BUT beat-edge gate | `OBSERVED` | `src/kubrick/gates/` at `2b11267` |
| Open PRs 164-167 do not own these new paths | `OBSERVED` | Their file lists |
| Local gate output must stay PROPOSED | `OBSERVED` | `AGENTS.md` |
| Weak or contradictory evidence must not pass | `OBSERVED` | `AGENTS.md` fail-closed rule |
| The closed marker list separates real films | `NOT_COMPUTABLE` | No labeled corpus is in this change |

## Author / date

- Author: Cursor Grok agent, on the operator request
- Date: 2026-12-12
