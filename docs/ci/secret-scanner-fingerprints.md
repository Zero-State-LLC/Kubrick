# Reviewed shot-evidence scanner findings

[Issue #156](https://github.com/Zero-State-LLC/Kubrick/issues/156) tracks
12 `generic-api-key` false positives from the three `evidence_key` fields
in `examples/local-review/observations.json`, its hub mirror, and two
historical commits. The owner approved this bounded correction on 2026-12-11.

`compile_review` in `src/kubrick/plan/shot_intent.py` fingerprints review
facts, provider prompts, and prior shot fingerprints. These are evidence
identifiers, not credentials. The three checked-in values matched regenerated
installed-demo output during diagnosis.

## PR #158 follow-up

The owner approved six additional findings from commit
`2a13966b46d65c344152a7e8a3b570bd147b7405`. All three identifiers in both
historical files matched the fresh native Mac first-film compile at
`0f73e0f`. The same two paths, rule and line numbers apply.
The combined shot-evidence set contains 18 reviewed findings.

## Exact scope

The root `.gitleaksignore` lists only the reviewed finding fingerprints.

Shot evidence:

- Commits `c24e992d70c30f6c2e0d7c35ada0b2f09246ce5f` and
  `df12c0f208ba9ca876a86623dfe676cc01964e79`.
- Paths `examples/local-review/observations.json` and
  `skills/kubrick/examples/local-review/observations.json`.
- Rule `generic-api-key`, lines 9, 54, and 106 in each file.

The existing scanner automatically reads this file. No workflow, scan rule,
severity gate, configuration allowlist, or observation bytes changed.
A future commit has a different fingerprint, even at the same path and line.
Do not extend these exceptions automatically when fixtures change.

The upstream mechanism is documented in
[Gitleaks 8.30.1](https://github.com/gitleaks/gitleaks/blob/v8.30.1/README.md#gitleaksignore).

## Causal-chain test token

Commit `fd8f48ee8aed6a03d7b63505ddbd55792d526c4b` added one test line in
`scripts/test_causal_chain_gate.py` and its hub mirror. The state token
`key_found` sat beside `collides_with`, and Gitleaks `generic-api-key`
matched that shape at line 356. The token is not a credential. The next
commit renames it to `latch_open`, so the current tree does not contain
the match. The two fingerprints cover only that historical commit.

The combined reviewed set is 20 findings.

## Reproduce the boundary checks

From a full development clone, with Git, Python 3.10+, and Gitleaks 8.30.1:

```sh
python tools/validate_gitleaks_fingerprints.py
```

The harness requires the exact 20-entry exception set. It scans a temporary
bare mirror without exceptions, then scans the source history with them.
The unfiltered control must report exactly the 20 reviewed findings; the
filtered scan must report none. Gitleaks automatically loads an ignore file
from its source directory even when an explicit ignore path is supplied,
so the bare mirror prevents that file from contaminating the control.

In a disposable Git repository the harness also requires detection of the
unchanged evidence values in a new commit, changed evidence at the same path,
and generated nonfunctional generic and GitHub credential-shaped probes.
Each negative control must return a failing scan status. Values and redacted
reports remain temporary; only result summaries are printed. Missing tools
or an unexpected scanner version fail rather than silently skipping checks.

This is a local regression harness, not a new CI workflow or an installed
Hermes command. Run it when reviewing any future exception change.
