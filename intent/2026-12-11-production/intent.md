# Reliable local production

## Problem
A timed failure can arrive at review without its coordinates. Partial projects
and stale evidence must never be mistaken for a completed production.

## Proposed outcome
Execute the owner's approved upgrade plan in stages. Preserve validated times,
qualify invalid input handling, resume local work safely, then add evidence-led
retakes and explicit editorial decisions. Qualify before release.

## Affected users and systems
Filmmakers, local review and export, CLI and MCP consumers, maintainers and CI.

## Constraints and non-goals
Keep offline operation, human authority, compatible artifacts, one rule owner
and zero static runtime cycles. No paid calls, publishing or automatic promotion.

## Open questions
The owner decides release scope after qualification. Independent filmmakers
and rights-cleared holdouts are required for the proposed field claims.

## Verified and assumed claims
OBSERVED at 2b11267. The FFmpeg branch of score_full discards supplied
intervals. INFERRED. Preserving them can reduce time spent finding a defect.
NOT_COMPUTABLE. Pilot improvement before independent measurement.

## Author and date
Codex, 2026-12-11. Requested by the owner in the execution goal.
