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

- Hosted CI remains blocked under [issue #153](https://github.com/Zero-State-LLC/Kubrick/issues/153).
- [PR #154](https://github.com/Zero-State-LLC/Kubrick/pull/154) records the
  separate Linux verification and missing-model GPU blocker.
- Independent, rights-cleared holdout labels remain required for pilot claims.

No runtime code, fixtures, workflows, model files, or generated media changed.
