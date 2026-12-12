# Symbolic interpretation evaluation

Status: accepted for implementation by the operator request on 2026-12-12.
Intent: [`intent/2026-12-12-symbolic-interpretation-eval/intent.md`](../../intent/2026-12-12-symbolic-interpretation-eval/intent.md).

## Problem Statement

Kubrick's symbolic core law is:

`observed form -> association -> recurrence under pressure -> mutation -> convergence with choice -> residue`

That law rejects `named concept -> decorative iconography -> explanation -> fixed meaning`.

The structured packet audit checks causal action, mutation, channel overlap, convergence load, cultural boundary, and premature closure. It does not check stage order across shots. It does not require observed visual evidence before an association claim. It does not record whether a character's pressure and choice survive into a later scene. A paid visual call is the wrong first reader for those questions.

Operators need a deterministic verdict, grounded in shot id and timestamp, before any paid visual model runs. Weak or contradictory input stays `NOT_COMPUTABLE`. A passing check is still local: authority stays `PROPOSED`.

## Solution

Add a pure evaluator at `src/kubrick/symbolic_eval/`. It does not import a vision client, and it does not write the project ledger or the pattern corpus.

The evaluator compiles one motif track into a deterministic automaton over the six stages above. A soft temporal check reports a satisfaction degree in `[0, 1]` for three formulas:

1. `ordered_progression`: each shot stays on the current stage or advances exactly one stage. The run starts before `observed_form`.
2. `predecessor_seen`: a stage is legal only when every earlier stage was accepted. On this automaton that score matches `ordered_progression`.
3. `eventually_residue`: a finished sequence must reach `residue`. An unfinished sequence reports a partial score and does not pretend the ending is known.

Hard order breaks are violations. An unfinished sequence with no break is incomplete. The machine never calls a visual model. Every violation carries `shot_id`, `timestamp`, `track_id`, `formula`, `code`, and `detail`.

Evidence checks run only after the automaton accepts the order:

- **Hint-free blind reader.** Residue content tokens must be recoverable from observed form and the text-stripped observation. Hints and prose do not count. A residue that appears only in hints fails.
- **Evidence before claim.** An association with no shot-grounded observed form fails before the claim text is treated as support.
- **Text-stripped ablation.** Association tokens that vanish once prose and hints are removed fail. A visual negation of a claim token (`no badge`) is a contradiction.
- **Action under pressure.** The action must be non-empty and share a content token with the observed form. Pressure must be non-empty. A convergence claim also needs a choice. An empty action and pressure is static decoration.
- **Anti-decorative guard.** Closure verbs (`symbolizes`, `represents`, `means`, `stands for`, `true meaning`) fail. High prevalence plus fewer than two recurrences, or a mutation of `none`, `unchanged`, or `same`, fails. Prevalence is an input fact. There is no icon-to-meaning table.

The pressure and choice ledger is shot-linked. Each dramaturgical choice needs `interaction_reason`, a `time_span` with start and end, and `provenance_ref`. If a character appears in a later scene and the open pressure for that symbol is neither carried nor released, the audit reports silent forgetting. Missing provenance is `NOT_COMPUTABLE`, not an accusation.

Cinematography uses three levels (`within_shot`, `cross_shot`, `sequence_trajectory`) and seven closed dimensions (`shot_scale`, `angle`, `composition`, `camera_movement`, `lighting`, `color`, `focal_length`). Unknown tokens are `NOT_COMPUTABLE`. A `hold` whose values differ, or a `change` whose values match, is a contradiction. This vocabulary is an evaluation rubric. It does not replace the film-grammar registry in [`docs/FILM-GRAMMAR.md`](../FILM-GRAMMAR.md).

`check --action eval` runs two fixtures in process: a clean progression must reach eval state `VERIFIED` with authority `PROPOSED` and `vlm_calls == 0`, and a stage skip must reach `REJECTED` on the same terms. No new CLI intent is added. [`SKILL.md`](../../SKILL.md) is unchanged.

Passing checks set the eval state to `VERIFIED`. The report `authority` remains `PROPOSED`. `VERIFIED` means the checks passed. It does not promote a ledger.

## User Stories

1. An operator evaluates a shot-tagged packet and receives a `PROPOSED` report with `vlm_calls` equal to 0.
2. An operator sees a shot id and timestamp when a motif skips or regresses a stage, and later checks do not run.
3. An operator gets `NOT_COMPUTABLE` for an unfinished progression that has not broken order, instead of a pass or a hard rejection.
4. An operator's association claim is rejected when it has no shot-grounded observed form.
5. An operator's claim is rejected when its content tokens survive only in prose or hints (text-stripped ablation).
6. An operator's claim is rejected when the stripped observation negates a claim token.
7. An operator's residue fails the blind reader when it is not recoverable from observed form. Hints do not rescue it. A residue that negates an observed token is a contradiction.
8. An operator's association is rejected when it names a static object and supplies no action under pressure.
9. An operator's high-prevalence motif is rejected when it lacks diegetic recurrence or mutation. A closure-verb explanation is rejected. Neither check consults an icon table.
10. An operator sees silent forgetting when a character returns in a later scene and an open pressure is neither carried nor released, with both shot ids identified. A later release closes that pressure, so a return after the release is not charged.
11. An operator gets `NOT_COMPUTABLE` when a choice row lacks interaction reason, time span, or provenance, and the audit does not invent a forgetting charge.
12. An operator receives within-shot, cross-shot, and sequence-trajectory results against the seven closed cinematography dimensions, with one rubric sentence per dimension. A trajectory or continuity value that is present but not a list of records is `NOT_COMPUTABLE`.
13. An operator can rely on the lifecycle: only the transitions in the table below are accepted, and every other pair leaves the state unchanged.
14. An operator running `check --action eval` executes the clean fixture and the stage-skip fixture with zero paid visual calls.

## Symbolic evaluation lifecycle

### States

| State | Meaning |
|---|---|
| `UNVERIFIED` | Packet accepted, no check has run |
| `AUTOMATON_CHECK` | Shot-tag order is under test |
| `EVIDENCE_STAGED` | Claims, ablation, pressure binding, cliche guard, and cinematography are under test |
| `BLIND_READER_CHECK` | Residue is tested against observed form only |
| `FORGETTING_AUDIT` | Pressure and choice ledger is under test |
| `VERIFIED` | Every check passed. Authority on the report is still `PROPOSED` |
| `REJECTED` | A check found a grounded violation |
| `NOT_COMPUTABLE` | Evidence is missing, unreadable, or unfinished |

`VERIFIED`, `REJECTED`, and `NOT_COMPUTABLE` are terminal.

### Events

| Event | Who emits it |
|---|---|
| `BEGIN` | Evaluator, once, from `UNVERIFIED` |
| `AUTOMATON_CLEAR` | Automaton status `CLEAR` |
| `AUTOMATON_VIOLATION` | Automaton status `VIOLATION` |
| `AUTOMATON_INCOMPLETE` | Automaton status `INCOMPLETE` |
| `EVIDENCE_CLEAR` | Claim checks and taxonomy both `CLEAR` |
| `EVIDENCE_VIOLATION` | Either claim checks or taxonomy `VIOLATION` |
| `EVIDENCE_INCOMPLETE` | No violation, and either side `INCOMPLETE` |
| `BLIND_RECOVERABLE` | Blind reader `CLEAR` |
| `BLIND_UNRECOVERABLE` | Blind reader `VIOLATION` |
| `BLIND_INCOMPLETE` | Blind reader `INCOMPLETE` |
| `LEDGER_CLEAR` | Forgetting audit `CLEAR` |
| `LEDGER_FORGOTTEN` | Forgetting audit `VIOLATION` |
| `LEDGER_INCOMPLETE` | Forgetting audit `INCOMPLETE` |

Violation outranks incomplete. Incomplete outranks clear. An unknown checker status is incomplete.

### Allowed transitions

| From | Event | To |
|---|---|---|
| `UNVERIFIED` | `BEGIN` | `AUTOMATON_CHECK` |
| `AUTOMATON_CHECK` | `AUTOMATON_CLEAR` | `EVIDENCE_STAGED` |
| `AUTOMATON_CHECK` | `AUTOMATON_VIOLATION` | `REJECTED` |
| `AUTOMATON_CHECK` | `AUTOMATON_INCOMPLETE` | `NOT_COMPUTABLE` |
| `EVIDENCE_STAGED` | `EVIDENCE_CLEAR` | `BLIND_READER_CHECK` |
| `EVIDENCE_STAGED` | `EVIDENCE_VIOLATION` | `REJECTED` |
| `EVIDENCE_STAGED` | `EVIDENCE_INCOMPLETE` | `NOT_COMPUTABLE` |
| `BLIND_READER_CHECK` | `BLIND_RECOVERABLE` | `FORGETTING_AUDIT` |
| `BLIND_READER_CHECK` | `BLIND_UNRECOVERABLE` | `REJECTED` |
| `BLIND_READER_CHECK` | `BLIND_INCOMPLETE` | `NOT_COMPUTABLE` |
| `FORGETTING_AUDIT` | `LEDGER_CLEAR` | `VERIFIED` |
| `FORGETTING_AUDIT` | `LEDGER_FORGOTTEN` | `REJECTED` |
| `FORGETTING_AUDIT` | `LEDGER_INCOMPLETE` | `NOT_COMPUTABLE` |

Any other pair is disallowed. The reducer returns the same state, `accepted=false`, and reason `DISALLOWED_TRANSITION`. It has no memory and no I/O.

```mermaid
stateDiagram-v2
  [*] --> UNVERIFIED
  UNVERIFIED --> AUTOMATON_CHECK: BEGIN
  AUTOMATON_CHECK --> EVIDENCE_STAGED: AUTOMATON_CLEAR
  AUTOMATON_CHECK --> REJECTED: AUTOMATON_VIOLATION
  AUTOMATON_CHECK --> NOT_COMPUTABLE: AUTOMATON_INCOMPLETE
  EVIDENCE_STAGED --> BLIND_READER_CHECK: EVIDENCE_CLEAR
  EVIDENCE_STAGED --> REJECTED: EVIDENCE_VIOLATION
  EVIDENCE_STAGED --> NOT_COMPUTABLE: EVIDENCE_INCOMPLETE
  BLIND_READER_CHECK --> FORGETTING_AUDIT: BLIND_RECOVERABLE
  BLIND_READER_CHECK --> REJECTED: BLIND_UNRECOVERABLE
  BLIND_READER_CHECK --> NOT_COMPUTABLE: BLIND_INCOMPLETE
  FORGETTING_AUDIT --> VERIFIED: LEDGER_CLEAR
  FORGETTING_AUDIT --> REJECTED: LEDGER_FORGOTTEN
  FORGETTING_AUDIT --> NOT_COMPUTABLE: LEDGER_INCOMPLETE
```

Stages after a terminal transition are not run. Their section status is `NOT_RUN`.

## Implementation Decisions

1. **New package, old audit left in place.** `src/kubrick/gates/audit_symbolic_structure.py` stays the packet anti-slop audit. Shot order, blind reading, the ledger audit, and the cinematography rubric live in `src/kubrick/symbolic_eval/` so the packet schema does not grow a second meaning.
2. **Pure reducer.** `state_machine.reduce` is the only lifecycle. The pipeline may emit only events from the table. It does not assign the terminal state directly.
3. **Automaton over a parser.** The three temporal formulas are implemented directly. A general temporal-logic parser is a larger surface than these three formulas need.
4. **Rejected tags do not rewind the motif.** A regression or skip is recorded. The accepted stage stays where it was, so a later legal advance is still judged against the last accepted stage.
5. **Order is timestamp, then shot id.** Input list order is not significant. Timestamps are `HH:MM:SS` (optional fractional seconds) or a non-negative number of seconds. An unreadable timestamp is incomplete.
6. **No icon table.** The cliche guard reads `prevalence`, `recurrence_count`, and `mutation` from the packet, plus closure verbs in the association string. It does not map objects to concepts.
7. **Blind bag.** Observed form on evidence rows, plus `text_stripped_observation`. Hints, prose, and the association sentence are excluded. Content tokens drop a fixed function-word list. A token of length 4 or more matches a visual token when one is a prefix of the other (`crack` and `cracked`).
8. **Taxonomy folds into the evidence event.** Claim checks and the three cinematography levels are one stage. Their reports stay separate. The worse status selects `EVIDENCE_CLEAR`, `EVIDENCE_VIOLATION`, or `EVIDENCE_INCOMPLETE`.
9. **Rubric is not film grammar.** Closed tokens and criteria live in the eval package. `assets/grammar/film_grammar.yaml` is not edited. Continuity carriers in [`docs/CONTINUITY.md`](../CONTINUITY.md) are unchanged.
10. **Eval hook, not a new command.** `run_hermes_evals.py` calls the evaluator on two YAML fixtures. Manifest actions and `SKILL.md` stay as they are.
11. **Hub mirror.** Root is the source of truth. After the payload change, `bash scripts/sync_hub_skill.sh` regenerates `skills/kubrick/`.

### Public behavior

`evaluate(packet)` returns a dict:

- `schema_version`: `1.0.0`
- `authority`: `PROPOSED`
- `status`: `VERIFIED`, `REJECTED`, or `NOT_COMPUTABLE`
- `state`: the terminal state name
- `vlm_calls`: `0`
- `transitions`: `{from, event, to, accepted}` for each accepted step
- `automaton`, `evidence`, `blind_reader`, `forgetting`, `taxonomy`: each has `status`, `violations`, `vlm_calls`, or `status: NOT_RUN` when that stage did not run

Automaton reports also include `satisfaction` and `formulas`. Taxonomy reports include `levels` for the three scopes and `criteria` for the seven dimensions.

### Cinematography rubric

| Dimension | Pass condition |
|---|---|
| `shot_scale` | Exactly one token from `extreme_wide`, `wide`, `medium_wide`, `medium`, `medium_close`, `close`, `extreme_close` |
| `angle` | Exactly one token from `eye_level`, `low`, `high`, `overhead`, `dutch` |
| `composition` | Exactly one token from `centered`, `rule_of_thirds`, `negative_space`, `frame_within_frame`, `leading_lines` |
| `camera_movement` | Exactly one token from `static`, `pan`, `tilt`, `dolly`, `track`, `crane`, `handheld` |
| `lighting` | Exactly one token from `high_key`, `low_key`, `backlight`, `side_light`, `practical`, `motivated_natural` |
| `color` | Exactly one token from `neutral`, `warm`, `cool`, `desaturated`, `saturated`, `monochrome` |
| `focal_length` | Exactly one token from `wide`, `normal`, `telephoto` |

`within_shot` applies that table. `cross_shot` checks `hold` (values equal) and `change` (values differ, and `reason` is non-empty). `sequence_trajectory` allows `tighten`, `hold`, and `widen` only on `shot_scale` and `focal_length`, using the order written above. The same directions on any other dimension are `NOT_COMPUTABLE`. A missing or empty trajectory or continuity list is no claim. A value that is present but not a list of records is `NOT_COMPUTABLE` and is not treated as an empty pass.

### Ledger

A later row that sets `release` for the same character and symbol closes that open pressure. Appearances after the release are not charged. A later row that carries pressure and does not set `release` keeps the pressure open for scenes after that row. A forgetting charge is the first later scene where the character appears and that scene neither releases the pressure nor carries it. A character who does not return is not charged. Scene order follows the earliest readable timestamp.

## Testing Decisions

Tests lock observable returns. They do not assert private helper names.

- The state-machine test lists every allowed pair and rejects every other pair of the eight states and thirteen events. A rejected call returns the input state.
- Automaton tests cover a full progression, a repeated stage, a skip, a regression that does not rewind, an unfinished sequence, a finished sequence that never reaches residue, an unknown stage, a missing shot id, and two motifs where one skip fails the packet.
- Evidence tests cover missing evidence, prose-only survival, visual negation, static decoration, an action that does not meet the observed form, closure verbs, high prevalence without mutation, and high prevalence that does mutate.
- Blind-reader tests cover a residue present in the frame, a residue present only in hints, a concept word absent from the frame, and a residue that negates an observed token.
- Forgetting tests cover a carried or released pressure, silent dropping on a later appearance, a release that closes the pressure before a further return, and a missing provenance ref that must not emit a forgetting code.
- Taxonomy tests cover the seven criteria keys, an unknown token, a broken hold, a change without a reason, a tighten that actually tightens, a tighten that widens, and a trajectory or continuity value that is not a list of records.
- Pipeline tests load `evals/symbolic-interpretation/clear.yaml` and `stage-skip.yaml`, assert authority and `vlm_calls`, and assert that a terminal transition leaves later sections `NOT_RUN`.
- A source scan asserts the package does not import a network or vision client.
- `check --action eval` runs the two fixtures. The suite must not call a paid visual model.

## Out of Scope

- ComfyUI provider adapter and preflight gate
- Audio QC, cue continuity, and pre-spend audio routing
- Deterministic pre-render, cut-seam, and retake gates
- Changes to `SKILL.md`, the intent manifest, or film-grammar assets
- Writes under `references/`, corpus mutation, and Forge promotion
- A general temporal-logic language
- Iconographic lookup tables, concept-first image generation, and fixed concept-object maps
- Live or paid visual-model calls, including in CI
- Official Hermes hub submission
