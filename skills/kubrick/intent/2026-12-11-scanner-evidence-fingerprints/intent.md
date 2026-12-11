# Accepted intent: distinguish shot fingerprints from credentials

Status: accepted by the owner in chat on 2026-12-11. Related issue: https://github.com/Zero-State-LLC/Kubrick/issues/156

## Problem

Gitleaks 8.30.1 flags three deterministic shot evidence fingerprints, mirrored in two paths and two historical commits, as 12 generic API key findings. This blocks the restored security workflow despite those values being reproducible from the public demo inputs.

## Proposed outcome

Use exact, reviewed finding fingerprints to exclude only the 12 verified false positives from gitleaks history results. Document why each is non-secret. Keep all scanner rules, whole-history coverage, severity gates, and fixture bytes unchanged. Verify that changed values, newly introduced findings, and representative credential test inputs still fail detection checks as expected.

## Affected systems

Repository secret-scanner metadata and a small validation harness. No runtime behavior, skill contract, provider calls, models, or creative artifacts change.

## Constraints

No broad path exclusions; no disabling generic-api-key; no reduction of scan scope; no changes to test or production evidence values to evade detection. No merge or official publication implied. The exact correction is subject to accepted intent and review under AGENTS.md.

## Verified and unverified

OBSERVED: all 12 locations concern evidence_key in examples/local-review/observations.json or its hub mirror at c24e992d and df12c0f2. The three current fixture values exactly matched fresh installed-demo compile output. Local gitleaks reproduced all 12 findings.

NOT YET VERIFIED: the proposed metadata mechanism suppresses only those findings while preserving detection of changed or new credentials. This is an implementation acceptance requirement, not a claim of current success.

## Owner decision

The owner approved this narrowly scoped scanner correction as an exception to the stop-and-escalate gate; keep fixtures, assertions, scanner rules and workflow behavior intact.

Author: Codex. Date: 2026-12-11.
