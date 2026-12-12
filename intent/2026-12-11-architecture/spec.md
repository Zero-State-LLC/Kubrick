# Migration plan

1. Inventory imports including lazy edges, state, scripts and packaging.
   Capture the unmodified suite. Classify identical function bodies by callers.
2. Move shared storyboard reads below orchestration. Test field precedence,
   fallback IDs, filtering, reference precedence and legacy imports.
3. Reuse scalar policies only where accepted types and failure modes match.
4. Recompute cycles and inspect remaining duplicates. Reject new cycles and
   duplication in pytest. Review diffs against the baseline and run CLI,
   packaging, lint and test checks. Record unresolved items in the progress file.

Each batch owns its caller changes, regression tests and generated payload.
Keep alternate semantics such as JEV top-level IDs and brief placeholders.
