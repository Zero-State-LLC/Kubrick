# Kubrick continuation, 2026-12-11

Canonical repository: `Zero-State-LLC/Kubrick`. The personal repository is stale.
The owner requested public visibility on 2026-12-11; GitHub confirmed PUBLIC.

## Current state

- PR #152 merged the accepted local filmmaker workflow into main at
  `df12c0f208ba9ca876a86623dfe676cc01964e79`, product 0.27.15.
- PR #154 merged with owner approval at
  `ffde0df7628a1809b42947e4def50004cb5cbf25`. Main CI, security and
  Hermes evals all passed on that commit.
- PR #155 merged with owner approval at
  `43210b541e83a96df752b529bb0324950253ec29`. All 12 pre-merge checks passed,
  including security, and scanner defect #156 closed automatically.
  Main CI and Hermes eval reruns on the earlier revision passed.
  Native Windows/macOS installer and Linux measured-media jobs passed on #155.
  See [hosted verification](../ci/macos-filmmaker-verification-2026-12-11.md#hosted-follow-up).
- Native macOS installation, reinstallation, installed smoke, rollback and
  fixture compile/review succeeded. See
  [the dated report](../ci/macos-filmmaker-verification-2026-12-11.md).

## Next work

1. Portable Mac review and optional OTIO verification are now complete.
   See the [follow-up evidence](../ci/macos-portable-review-2026-12-11.md).
   The actual original Mac ZIP and supplemental editorial artifacts are
   attached to the repository release; links are in that report.
2. Preserve the bounded scanner correction for #156. Hosted runner blocker
   #153 and scanner defect #156 are closed. No runtime defect was found in
   this follow-up.
3. Resume GPU verification on the original host after its missing model
   files are supplied. PR #154 records seed 2715 failing before queueing;
   no new visual result or seed-2716 retry has been established.
4. Obtain independently labelled, rights-cleared holdout projects before
   making pilot accuracy claims. Fixture results do not replace this gate.

Read `AGENTS.md` and `intent/2026-12-10-local-filmmaker-workflow/intent.md`
before further changes. No official hub submission, spending, or canonical
creative promotion is authorized by this handoff.

## Work that remains gated

- GPU rendering: original host and the three model files documented in the
  Linux report are still required. No replacement host or render was used.
- Pilot evaluation: owner/designated reviewers must supply independently
  labelled, rights-cleared holdout projects. Do not relabel fixtures as a pilot.
- Telemetry collector #150: jurisdiction, privacy, storage and budget decisions
  remain owner gates. Its design does not authorize implementation.
- This follow-up is verification and documentation only; merging its PR remains
  a separate authorization under the accepted intent.
