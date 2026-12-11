# Kubrick continuation, 2026-12-11

Canonical repository: `Zero-State-LLC/Kubrick`. The personal repository is stale.

## Current state

- PR #152 merged the accepted local filmmaker workflow into main at
  `df12c0f208ba9ca876a86623dfe676cc01964e79`, product 0.27.15.
- PR #154 remains open with Linux verification evidence. Its review reports
  no findings; hosted jobs failed before execution because of billing.
- Native macOS installation, reinstallation, installed smoke, rollback and
  fixture compile/review succeeded. See
  [the dated report](../ci/macos-filmmaker-verification-2026-12-11.md).

## Next work

1. Publish this evidence branch and open a PR, authorized by the owner on
   2026-12-11. Merge authorization remains a separate gate under the accepted
   local filmmaker intent.
2. Owner restores hosted Actions service (#153); then rerun existing checks
   without weakening coverage or assertions.
3. Resume GPU verification on the original host after its missing model
   files are supplied. PR #154 records seed 2715 failing before queueing;
   no new visual result or seed-2716 retry has been established.
4. Obtain independently labelled, rights-cleared holdout projects before
   making pilot accuracy claims. Fixture results do not replace this gate.

Read `AGENTS.md` and `intent/2026-12-10-local-filmmaker-workflow/intent.md`
before further changes. No official hub submission, spending, or canonical
creative promotion is authorized by this handoff.
