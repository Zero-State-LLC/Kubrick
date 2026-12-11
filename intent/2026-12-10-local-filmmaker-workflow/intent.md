# Intent for the local filmmaker workflow

Status: accepted by the owner in chat on 2026-12-10, including pilot criteria. Base: bf31d25, product 0.27.15.

## Problem

A filmmaker can compile the authority-transfer scene, but cannot follow one shot from its intended beat to verified board bytes, timed take evidence, a bounded repair proposal and a portable editorial handoff. The EP-01 replay also accepts an empty selection.

## Proposed outcome

1. Repair false QA successes under the existing hold and take contracts. Report replay completeness, reject unusable runner results and metric inputs, and carry known failed sample times without assigning a time to old untimed evidence.
2. Extend the existing compiler, ledger, impact analysis and provider packets to preserve scoped ownership, beat, visible lock and residue across two contrasting scenes. A one-beat-early transfer must identify the offending shot. Ambiguous inputs must name the missing fact.
3. Add opt-in local FFprobe/FFmpeg measurements with actual presentation timestamps, bounded decoding and per-check provenance. Bind board receipts to image bytes, shot, applicable locks, reference pack and configuration. Evaluate a head detector before changing crop defaults.
4. Freeze and score a grouped, independently labelled holdout. Proposed pilot criteria are at most 10% clean blocks and at least 90% confirmed critical detections, with at least 50 clean and 30 critical examples across at least two held-out projects. Report abstentions separately, uncertainty, project clustering and small slices.
5. Extend the existing CLI, retake router and bundle with portable shot review and optional OTIO editorial export. Verify the installed zero-call workflow, move and reopen the bundle, round-trip rational timing and run native install/smoke tests.

## Affected users / systems

Hermes filmmakers and editors using the existing CLI. Owners include the plan compiler and ledger, provider capabilities, board and hold gates, QC and edit routing, review bundle, schemas, fixtures, generated hub and CI.

## Constraints / non-goals

Keep creative outputs PROPOSED and preserve explicit promotion, scoped locks and reasoned opt-outs. Keep heavyweight dependencies optional. Keep the coverage floor, public and legacy entry points, envelope and product versions, and the separate OpenClaw edition. Leave telemetry collector decisions to #150. Publishing, filing external issues, merging, spend and official hub submission require separate authorization.

## Open questions

The owner decides acceptance of this scope and of the proposed pilot thresholds before evaluation. Independent labels, adjudication, rights clearance and held-out projects must come from the owner or designated reviewers. A local ComfyUI render can exercise the workflow. It supplies no independent label.

## Verified / assumed claims

| Claim | Label | Basis |
|---|---|---|
| Canonical main matches the audited commit. | OBSERVED | GitHub comparison, 0 commits ahead and behind. |
| The original three targeted test files pass, and selecting 999 returns success without a take. | OBSERVED | Windows baseline, 17 tests, routed recorded replay. |
| EP-01 reports 11/60 clean blocks and 7/7 defective blocks for lock questions, and 0/15 subtle identity catches at 0.50. | OBSERVED | Historical board calibration report, distinct experiments. |
| Accuracy on new filmmakers' projects satisfies the proposed pilot criteria. | NOT_COMPUTABLE | No independent holdout supplied. |

## Author / date

Astra for owner review, 2026-12-10.
