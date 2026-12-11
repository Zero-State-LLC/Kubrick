# Native macOS filmmaker verification, 2026-12-11

OBSERVED against commit `df12c0f208ba9ca876a86623dfe676cc01964e79`
and tree `90e6f38317a5c4cba9cc2c3a7965cf367f18de23`.

Environment: macOS 26.3.1 (25D2128), Python 3.12.13, isolated virtual
environment and isolated `HERMES_HOME`. Base dependencies were PyYAML
6.0.4 and jsonschema 4.26.0. This was not the pinned full CI profile.

## Results

- PASS: `bash install.sh`, installation of a second copy, installed
  `python scripts/kubrick.py do check --action smoke`, and
  `bash install.sh --rollback`. A marker containing `original` in the
  first installation was restored by rollback.
- PASS: installed authority-transfer storyboard compile and review bundle
  commands from [the operator guide](../LOCAL-FILMMAKER-WORKFLOW.md).
  Both returned zero; `index.html` and `review.json` were created.
- OBSERVED: the review directory was copied to a separate location.
  Browser rendering and relocated media playback were not checked.
- OBSERVED: compiler diagnostics included missing duration warnings,
  with the documented output reporting an 8-second default per shot.

The demo used existing fixture observations and made no provider calls.
These results do not establish new board quality, pilot accuracy, native
Windows results, optional OTIO support, or full-suite coverage.

## Remaining work

- Hosted runner execution was restored after the owner made the repository
  public. The remaining security check defect is
  [issue #156](https://github.com/Zero-State-LLC/Kubrick/issues/156).
- [PR #154](https://github.com/Zero-State-LLC/Kubrick/pull/154) records the
  separate Linux verification and missing-model GPU blocker.
- Independent, rights-cleared holdout labels remain required for pilot claims.

No runtime code, fixtures, workflows, model files, or generated media changed.

## Hosted follow-up

On 2026-12-11, public visibility was confirmed and the blocked runs were
restarted without workflow changes.

- [Main CI, attempt 2](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48816925663/attempts/2)
  passed: 655 tests passed, 6 skipped, and 5 subtests passed. The existing
  subprocess-aware coverage command with `--fail-under=75` succeeded.
  Its last-line log output does not report the exact coverage percentage.
- [Main Hermes evals, attempt 2](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48816925594/attempts/2)
  passed.
- [PR #155 native and media profiles, attempt 2](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48855282034/attempts/2)
  passed on evidence revision `8d44957449d7bd7f4046d4c256cad449806d5f44`:
  native Windows installer, native macOS installer, and Linux measured media.
- [PR #155 CI, attempt 2](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48855281919/attempts/2)
  and [Hermes evals](https://github.com/Zero-State-LLC/Kubrick/actions/runs/48855281948/attempts/2)
  passed on that same revision.
- The security run failed on 12 full-history `generic-api-key` matches.
  All refer to three deterministic `evidence_key` fields in local-review
  observations, their hub mirror, and two commits. All three current
  fixture values matched the regenerated installed compile. The bounded
  defect is #156; no scanner configuration or fixture was changed.

These hosted results extend platform verification. They do not establish
GPU render quality or independent pilot accuracy.
