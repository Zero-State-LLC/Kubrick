# Symbolic interpretation evaluation

## Problem

Kubrick can audit a symbolic packet for causal action, mutation, channel
overlap, and premature closure. It cannot check the core progression
`observed form -> association -> recurrence under pressure -> mutation ->
convergence with choice -> residue` as a shot-ordered sequence, and it cannot
reject decorative or hint-dependent readings before a paid visual call.

The screen law is that progression. A reading that starts from a named concept
and ends at a fixed meaning is out of bounds.

## Proposed outcome

A pure evaluation layer, local and PROPOSED, that:

- compiles the progression into a deterministic shot-tag automaton and a soft
  temporal check with shot-id and timestamp on every violation
- stages evidence before association claims, including a hint-free blind
  reader, text-stripped ablation, action-under-pressure grounding, and a
  decorative-cliche guard that does not use an icon lookup table
- keeps a shot-linked pressure and choice ledger and flags silent forgetting
- scores cinematography at three levels against a closed seven-dimension rubric
- moves only through an explicit eval state machine

The spec is
[`docs/specs/2026-12-12-symbolic-interpretation-eval.md`](../../docs/specs/2026-12-12-symbolic-interpretation-eval.md).

Out of scope: ComfyUI, audio routing, pre-render and retake gates, `SKILL.md`
changes, new CLI intents, `references/` writes, corpus mutation, Forge
promotion, and live paid visual calls.

## Affected users / systems

Hermes operators running `check --action eval`, and contributors extending
symbolic QA. The public skill contract is unchanged. `check --action eval`
gains two in-process fixtures.

## Constraints / non-goals

Fail closed. Weak or contradictory evidence is `NOT_COMPUTABLE`. Local
verdicts stay `PROPOSED` even when the eval state is `VERIFIED` (checks
passed, not Forge promotion). No iconographic lookup table, no concept-first
image map, no fixed concept-object map. No new deploy or pin workflow.

## Open questions

None for this slice. Whether a later intent should surface the evaluator as a
named CLI action is an owner decision. This work does not decide it.

## Verified / assumed claims

| Claim | Label | Basis |
|---|---|---|
| Structured symbolic audit does not check shot-order stage progression | `OBSERVED` | `src/kubrick/gates/audit_symbolic_structure.py` |
| `check --action eval` is `run_hermes_evals.py` and does not call a paid VLM | `OBSERVED` | `kubrick.manifest.yaml`, `src/kubrick/runtime/run_hermes_evals.py` |
| Film grammar on main is prompt vocabulary, separate from symbolic transformation | `OBSERVED` | `docs/FILM-GRAMMAR.md` |
| Shot-ordered stage checks belong in a new package rather than the packet audit | `INFERRED` | The packet audit's input has no shot ids or timestamps |

## Author / date

- Author: agent, implementing the operator request that named this layer and told the agent to spec, test, and open a PR
- Date: 2026-12-12
