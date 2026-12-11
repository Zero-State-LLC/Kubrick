# Kubrick continuation, 2026-12-11

Canonical repository: `Zero-State-LLC/Kubrick`. The personal repository is stale.
The owner requested public visibility on 2026-12-11; GitHub confirmed PUBLIC.

## Current state

- PR #152 merged the accepted local filmmaker workflow into main at
  `df12c0f208ba9ca876a86623dfe676cc01964e79`, product 0.27.15.
- PR #154 remains open with Linux verification evidence. Its initial jobs
  failed before execution because of billing; reruns now execute.
- PR #155 publishes the macOS evidence. Main CI and Hermes eval reruns passed.
  Native Windows/macOS installer and Linux measured-media jobs passed on #155.
  See [hosted verification](../ci/macos-filmmaker-verification-2026-12-11.md#hosted-follow-up).
- Native macOS installation, reinstallation, installed smoke, rollback and
  fixture compile/review succeeded. See
  [the dated report](../ci/macos-filmmaker-verification-2026-12-11.md).

## Next work

1. Review PRs #154 and #155. Merge authorization remains a separate gate
   under the accepted local filmmaker intent.
2. The owner approved the bounded correction for scanner defect #156.
   PR #155 includes exactly 12 historical finding exceptions and a regression
   harness; rules, fixtures and workflow behavior remain unchanged. See
   [scope and verification](../ci/secret-scanner-fingerprints.md).
   Merge remains gated. Hosted runner blocker #153 is closed.
3. Resume GPU verification on the original host after its missing model
   files are supplied. PR #154 records seed 2715 failing before queueing;
   no new visual result or seed-2716 retry has been established.
4. Obtain independently labelled, rights-cleared holdout projects before
   making pilot accuracy claims. Fixture results do not replace this gate.

Read `AGENTS.md` and `intent/2026-12-10-local-filmmaker-workflow/intent.md`
before further changes. No official hub submission, spending, or canonical
creative promotion is authorized by this handoff.
