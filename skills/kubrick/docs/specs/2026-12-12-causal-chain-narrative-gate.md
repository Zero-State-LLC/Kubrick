# Causal-chain narrative gate

Status: accepted for implementation by the operator request on 2026-12-12.
Intent: [`intent/2026-12-12-causal-chain-narrative-gate/intent.md`](../../intent/2026-12-12-causal-chain-narrative-gate/intent.md).

This gate checks a storyboard or plan for a THEREFORE / BUT causal chain.
It is opt-in. A document that does not declare causal fields stays
`UNVERIFIED` and is not a failure. Local verdicts stay `PROPOSED`. Nothing
here promotes a chain to Continuity Forge, and this spec does not change
`SKILL.md`.

## Modules

| Module | Role |
|---|---|
| [`src/kubrick/gates/causal_reducer.py`](../../src/kubrick/gates/causal_reducer.py) | Pure state table |
| [`src/kubrick/gates/causal_model.py`](../../src/kubrick/gates/causal_model.py) | Field readers and records |
| [`src/kubrick/gates/causal_parse.py`](../../src/kubrick/gates/causal_parse.py) | Beat list and edge parsing |
| [`src/kubrick/gates/causal_ground.py`](../../src/kubrick/gates/causal_ground.py) | State grounding and cut seams |
| [`src/kubrick/gates/causal_chain.py`](../../src/kubrick/gates/causal_chain.py) | Lifecycle, cadence, and CLI |
| [`src/kubrick/gates/causal_blind_reader.py`](../../src/kubrick/gates/causal_blind_reader.py) | Hint-free local classifier |
| [`scripts/causal_chain_gate.py`](../../scripts/causal_chain_gate.py) | Entry point |

`audit_symbolic_structure` and `audit_anti_slop` are unchanged. They score
different packets. Call the entry point when a plan declares causal fields:

```bash
python scripts/causal_chain_gate.py --input plan.json
python scripts/causal_chain_gate.py --input plan.yaml --output out/causal.json
```

Exit `0` for `UNVERIFIED` or `PASSED`, `1` for `REJECTED`, and `4` for
`NOT_COMPUTABLE`.

## When the gate engages

The gate engages when the document has `causal_edges` or `cut_seams`, or when
any object in the beat list has one of these keys: `transition_type`,
`causal_link`, `montage_group_id`, `produces_state`, `active_goal`,
`collides_with`, `consumes_state`, `cut_seam`.

The beat list is `beats`, else `shots`, else `frames`. Each beat needs one id,
read from `beat_id`, else `shot_id`, else `frame_id`, else `id`. Two id fields
that disagree are `BEAT_ID_INVALID`.

## Beat-edge contract

Adjacent beats are consecutive objects in that list. The connector for
`beat_i -> beat_{i+1}` lives on the destination beat, or on a `causal_edges`
row:

```json
{
  "source": "b1",
  "target": "b2",
  "transition_type": "THEREFORE",
  "causal_link": "She uses the key, so the door opens."
}
```

`transition_type` must be the string `THEREFORE` or `BUT` after trimming and
case-folding (`therefore` is `THEREFORE`). `AND_THEN`, `and then`, and
`and-then` are `CAUSAL_GAP`. Any other token, or a non-string, is
`FIELD_TYPE_INVALID`. A missing or blank `transition_type` or `causal_link`
on a required pair is `CAUSAL_GAP`. Types are checked before any set lookup,
so a list or object cannot be mistaken for a connector.

If the beat and `causal_edges` both declare a connector and the values
differ, the code is `EDGE_CONFLICT`. A row whose `source` and `target` are
not an adjacent pair, or a repeated pair, is also `EDGE_CONFLICT`.

### Montage opt-out

A pair is exempt when both beats have the same non-empty string
`montage_group_id`. An exempt pair does not need `THEREFORE` or `BUT`.
Blank ids do not form a group. A non-string id is `FIELD_TYPE_INVALID`.

Exempt pairs are omitted from the cadence run. They do not reset it. Three
`THEREFORE` edges with a montage pair between them are still three
consecutive `THEREFORE` edges.

## Cadence

After every required pair has a readable `THEREFORE` or `BUT`, the gate
walks those edges in order. Three or more of the same connector in a row
fail:

| Run | Code | Meaning |
|---|---|---|
| 3+ `THEREFORE` | `CADENCE_FLAT` | Consequence with no friction |
| 3+ `BUT` | `CADENCE_WHIPLASH` | Reversals with no cause under them |

Two in a row is allowed. The shape the rule protects is "this happens, but
X, therefore Y, but Z": `BUT`, `THEREFORE`, `BUT`.

## State grounding

State fields are optional. When they are absent, the edge skips this check.
When they are present, types are validated during edge checking, before any
membership test. A string or a list of non-empty strings is valid. A number,
boolean, object, empty string, or mixed list is `FIELD_TYPE_INVALID`.

For a `THEREFORE` edge, `consumes_state` on the destination (or the edge row)
must name only states in the source beat's `produces_state`. One side
without the other is `GROUNDING_MISSING`. A token outside the produced set
is `GROUNDING_CONTRADICTION`. A `THEREFORE` edge that also declares
`collides_with` is `GROUNDING_CONTRADICTION`.

For a `BUT` edge, `collides_with` must name only tokens in the source beat's
`active_goal` or `produces_state`. Declaring `consumes_state` on a `BUT`
edge is `GROUNDING_CONTRADICTION`. Declaring a goal, a produced state, or a
collision without the matching counterpart is `GROUNDING_MISSING`.

Tokens match exactly after trimming. `Door` and `door` are not the same state.

## Cut-seam alignment

Seam metadata is optional. When a `cut_seam` object or a `cut_seams` row is
present, it must be an object with string keys and at least one alignment
field. Wrong types fail during edge checking.

| Field | Type | Reading |
|---|---|---|
| `momentum` | `carryover`, `consequence`, `break`, or `none` | carryover or break |
| `consequence_carryover` | boolean | carryover when true |
| `equilibrium_break` | boolean | break when true |
| `framing_turn` | boolean | break when true |
| `eyeline_turn` | boolean | break when true |
| `audio_cue_turn` | boolean | break when true |

`THEREFORE` expects carryover evidence and no break evidence.
`BUT` expects break evidence and no carryover evidence. A readable seam on
the wrong side is `CUT_SEAM_MISALIGN`. A seam that claims both families, or
two seam declarations that disagree, is `CUT_SEAM_CONTRADICTION`.

Unknown keys are ignored. A difference in an unknown field is not a
disagreement. `source` and `target` on a `cut_seams` row name the pair and
are not alignment evidence. Boolean fields must be real booleans. `1` and
`"yes"` are not true.

## Blind-reader check

`classify_causal_read(source_text, target_text, causal_link)` never takes
`transition_type`. Prose is `text`, `description`, `action`, and `summary`
on each beat, and each of those must be a string when present.

Reading order is the source beat, then the causal link, then the target
beat. The later marker wins. Markers inside the link count only when the
link also names an event, so a link that is only the word `THEREFORE` reads
as `AND_THEN`. A link made only of connector labels, including `AND_THEN`
and `and then`, also reads as `AND_THEN`. Matching is case-insensitive,
including a letter whose lowercase form is longer than the original letter.

Consequence markers: `as a result`, `caused by`, `leads to`, `resulting in`,
`which causes`, `which forces`, `so that`, `consequently`, `because`,
`therefore`, `hence`, `thus`, `so`. The word `so` is ignored when the next
word is `far`, `much`, `many`, or `long`.

Adversative markers: `even though`, `nevertheless`, `unexpectedly`,
`although`, `however`, `despite`, `instead`, `whereas`, `though`, `yet`,
`but`.

Matches use word boundaries. Longer phrases claim their span first, so
`button` is not `but`. Prose with neither family reads as `AND_THEN`.

| Authored | Blind read | Code |
|---|---|---|
| `THEREFORE` or `BUT` | `AND_THEN` | `WEAK_CAUSAL_READ` |
| `THEREFORE` or `BUT` | the other family | `BLIND_TYPE_MISMATCH` |
| same family | same family | clear |

## Failure codes

| Code | State | When |
|---|---|---|
| `DOCUMENT_SHAPE_INVALID` | `NOT_COMPUTABLE` | Input is not an object, or the engaged beat list is missing or not a list |
| `FIELD_TYPE_INVALID` | `NOT_COMPUTABLE` | A declared field has the wrong type, or a seam has no alignment fields |
| `BEAT_ID_INVALID` | `NOT_COMPUTABLE` | Missing, blank, or disagreeing ids |
| `DUPLICATE_BEAT_ID` | `NOT_COMPUTABLE` | The same id appears twice |
| `EDGE_CONFLICT` | `NOT_COMPUTABLE` | Dangling, repeated, or disagreeing declarations |
| `CAUSAL_GAP` | `REJECTED` | Missing, blank, or `AND_THEN` connector |
| `CADENCE_FLAT` | `REJECTED` | 3+ consecutive `THEREFORE` |
| `CADENCE_WHIPLASH` | `REJECTED` | 3+ consecutive `BUT` |
| `GROUNDING_MISSING` | `REJECTED` | A declared state reference has no counterpart |
| `GROUNDING_CONTRADICTION` | `REJECTED` | A declared reference names the wrong state or the wrong connector |
| `CUT_SEAM_MISALIGN` | `REJECTED` | A readable seam does not match the connector |
| `CUT_SEAM_CONTRADICTION` | `NOT_COMPUTABLE` | A seam claims both carryover and a break, or two seams disagree |
| `WEAK_CAUSAL_READ` | `REJECTED` | Authored `THEREFORE` or `BUT` blind-reads as `AND_THEN` |
| `BLIND_TYPE_MISMATCH` | `REJECTED` | Authored family and blind family disagree |

The lifecycle stops at the first failing stage. A `CAUSAL_GAP` is reported
without a cadence code in the same result. A type error is reported without
the later semantic codes. `NOT_COMPUTABLE` wins over `REJECTED` inside a
stage.

Every result carries `"authority": "PROPOSED"`. `PASSED` means the chain
satisfied this gate. It does not promote the plan.

## Reducer

Cut-seam alignment and state grounding share `CHECKING_GROUNDING`. Unreadable
field types stop in `CHECKING_EDGES`. A readable seam that contradicts itself
uses `GROUNDING_BLOCKED`. A document that never engages does not send `START`.

| State | Event | Next |
|---|---|---|
| `UNVERIFIED` | `START` | `CHECKING_EDGES` |
| `CHECKING_EDGES` | `EDGES_CLEAR` | `CHECKING_CADENCE` |
| `CHECKING_EDGES` | `EDGES_REJECT` | `REJECTED` |
| `CHECKING_EDGES` | `EDGES_BLOCKED` | `NOT_COMPUTABLE` |
| `CHECKING_CADENCE` | `CADENCE_CLEAR` | `CHECKING_GROUNDING` |
| `CHECKING_CADENCE` | `CADENCE_REJECT` | `REJECTED` |
| `CHECKING_GROUNDING` | `GROUNDING_CLEAR` | `BLIND_READ_CHECK` |
| `CHECKING_GROUNDING` | `GROUNDING_REJECT` | `REJECTED` |
| `CHECKING_GROUNDING` | `GROUNDING_BLOCKED` | `NOT_COMPUTABLE` |
| `BLIND_READ_CHECK` | `BLIND_CLEAR` | `PASSED` |
| `BLIND_READ_CHECK` | `BLIND_REJECT` | `REJECTED` |
| `BLIND_READ_CHECK` | `BLIND_BLOCKED` | `NOT_COMPUTABLE` |

Every other pair is disallowed, including every event from `PASSED`,
`REJECTED`, and `NOT_COMPUTABLE`. `reduce_causal` checks that both arguments
are strings before it touches the table.

```mermaid
stateDiagram-v2
    [*] --> UNVERIFIED
    UNVERIFIED --> CHECKING_EDGES: START
    CHECKING_EDGES --> CHECKING_CADENCE: EDGES_CLEAR
    CHECKING_EDGES --> REJECTED: EDGES_REJECT
    CHECKING_EDGES --> NOT_COMPUTABLE: EDGES_BLOCKED
    CHECKING_CADENCE --> CHECKING_GROUNDING: CADENCE_CLEAR
    CHECKING_CADENCE --> REJECTED: CADENCE_REJECT
    CHECKING_GROUNDING --> BLIND_READ_CHECK: GROUNDING_CLEAR
    CHECKING_GROUNDING --> REJECTED: GROUNDING_REJECT
    CHECKING_GROUNDING --> NOT_COMPUTABLE: GROUNDING_BLOCKED
    BLIND_READ_CHECK --> PASSED: BLIND_CLEAR
    BLIND_READ_CHECK --> REJECTED: BLIND_REJECT
    BLIND_READ_CHECK --> NOT_COMPUTABLE: BLIND_BLOCKED
```

`PASSED` in that diagram is still `PROPOSED`. The machine has no promotion
event.
