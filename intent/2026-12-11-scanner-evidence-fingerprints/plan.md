# Implementation plan

1. Add the 12 reviewed commit/path/rule/line fingerprints to the root
   `.gitleaksignore`, with their provenance and issue reference. Use the
   scanner's existing automatic ignore-file support. Change no scan rules,
   workflow, source observations, or severity threshold.
2. Add a standalone stdlib harness under `tools/` requiring Gitleaks 8.30.1.
   Compare full-history results with an empty ignore file and the reviewed
   file. Require exactly 12 original findings and zero residual findings.
3. In a disposable Git repository, prove the original observations in a new
   commit still fail; a changed evidence key at the same path still fails;
   and synthetic generic and GitHub credentials still fail. Reports are
   redacted, generated values are temporary, and no credentials are printed.
4. Document the exception's exact limits and reproduction command, update
   the handoff, regenerate the hub mirror, and run documentation gates.
5. Commit, push to PR #155, update its title and description to cover the
   final scope, and observe full hosted verification. Leave merging gated.

The ignore mechanism is documented upstream for the scanner version used:
https://github.com/gitleaks/gitleaks/blob/v8.30.1/README.md#gitleaksignore
