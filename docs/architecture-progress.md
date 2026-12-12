# Architecture progress

## Baseline at a6d2a5f

Run python tests/test_architecture.py for the complete static production
adjacency list. The initial 158 modules have 402 edges including lazy
and typing imports. Dynamic plugins, subprocesses and host calls are
outside this graph. Count the root once. The Hermes mirror is generated.

## Ownership map

| Boundary | Authority and state | Constraints |
|---|---|---|
| Discovery and installation | Host profiles and host_install own project-local revisions and payload inventory | Preserve separate OpenClaw distribution and launcher paths |
| CLI and MCP | scripts route to cli, intent_router and mcp_operations. project_context and caller_paths resolve files | Keep legacy commands, envelopes and caller working directories |
| Surfaces | surface_compilers dispatches design, image, script and video. production_surface binds strictness per context | No process-wide changes to strict mode |
| Planning | compile_brief, shot_plan and retime_plan own proposed plans and clocks. take_ledger owns observed reuse. revision_evidence tracks invalidation | Never silently promote a take |
| Prompts and adapters | Prompt modules render locks. Adapters translate packets. Provider tables and caps own supported capabilities | Keep provider defaults and duration rules separate |
| Gates and QC | Board receipts bind evidence. JEV handles judge calls. QC owns measurements, drift and edit routes | Missing evidence stays unknown. Preserve retry limits and local-only checks |
| Corpus | references and schemas define input. Symbolic ledger and proposal tools record outcomes | No automatic corpus edits |
| Review UI | filmmaker_review assembles portable data. filmmaker_review_html owns presentation | Keep relative media paths and optional OTIO |
| Runtime | io_safety and structured_io read artifacts. runtime_deps loads optional packages. diagnostics, provenance and telemetry_store own distinct records | Preserve opt-in telemetry, local files and error contracts |
| Build | pyproject, pinned requirements, scripts, tests, tests_audit, evals and GitHub workflows | Preserve lint ratchet, coverage and sync checks |

## Optimization pool and decisions

- First migrate character, reference, frame, cast and join reads. Then
  consolidate scalar conversion, then break remaining orchestration cycles.
- Inspect identical load/save, timestamps, hashes, prompt findings and
  mappings individually. Matching syntax alone cannot establish ownership.
- Keep CLI shims for import and script callers. Keep generated copies for
  independent installs. Neither is an alternate source of truth.
- Owner decisions pending for unifying JEV and provider ID fallback,
  numeric-string thresholds, blank-token handling and changing authentication,
  retry, storage, cache lifetime or evidence policy. No new service required.

## Verification log

Initial hub check passed. Baseline suite started with pinned CI dependencies
on Windows Python 3.13. See subsequent entries for results.

### ADR 1. Storyboard reads belong below the compiler

A dedicated pure reader avoids making gates import shot orchestration or
adding prompt dependencies to continuity locks. Seven character selectors,
two reference selectors, join, screen, frame, shot and label readers now
share plan.storyboard. Old public imports resolve to the same objects.
JEV keeps top-level shot IDs. Contract and focused runs passed (39 and 35,
overlapping), plus 847 old/new evaluations across mixed and missing fields.

### ADR 2. Share coercion by accepted input and return type

Reuse runtime.value_coerce across adapters, planning, providers, gates,
prompts and QC. Keep text_items separate from placeholder-aware brief
parsing, strict numbers separate from string parsing, and a borrowed
Mapping separate from a copied dictionary with string keys. The provider
number export remains available. Seventeen scalar and ratchet tests passed.

### ADR 3. Check out skill frontmatter with LF

The initial Windows run reported 679 passes, ten skips and two failures.
Git converted the skill header to CRLF. Pin SKILL.md to LF for both
distributions. All eight Hermes tests passed without changing the skill blob.
The host lifecycle test overlapped payload edits. It passed on an untouched
archive and all seven host tests passed on rerun. Use frozen inputs for signoff.

### ADR 4. Put scope, camera and timing policy below their callers

Hold scope now owns cast membership, location and shot lookup. The judge,
lint and positive-lock paths share it without importing each other.
Planning fields owns camera normalization. Shot warnings and duration reads
live beside storyboard fields. Provider limits consumes the already-resolved
capabilities for short beats. Retiming still rejects string overrides.
This removes dependencies on prompt compilation for these decisions.
Focused verification passed 45 tests and 18 follow-up checks, including the
500-line gate after moving threshold resolution out of the capability table.

### ADR 5. Separate lock evaluation from prompt compilation

Two tests reproduced a process-wide recursion guard suppressing a second
request and a warning calling the renderer. A context-local guard would
still compile prompts twice. Instead, only the public lock table compiles.
Carrier rows use adapter text when supplied. A positive line can be missing
or verified, but neither case is negative-only. Warnings therefore need
no generated text. Both paths share reference scope and evidence ordering.
The two regressions now pass, along with 50 focused lock and board tests.
The static graph now has only two reciprocal type-only pairs. Two long
lines from earlier migrations were wrapped after the lint ratchet flagged them.

### ADR 6. Reject import cycles and duplicate shared readers in CI

The full contributor profile collects tests/test_architecture.py. It
topologically checks 161 production modules and 427 static runtime edges,
including function-local imports. Two additional annotation-only imports
connect board results to backend types and artifact writing to engine
types. Keep those under TYPE_CHECKING. The duplicate check compares
function bodies after excluding docstrings. It catches copied implementations,
not all semantic equivalents. All 18 tests under tests/ passed.

### ADR 7. Keep retrieval modes distinct, share decisions and writes

At 842ca34 the frozen full verification profile passed with 691 tests,
ten skips, 22 Hermes evals and 83% coverage. A separate comparison against
a6d2a5f matched 56 planning outputs across eight inputs byte for byte.

Both retrieval entry points now use the same selection fields, hard
collision policy and receipt writer. Preserve registry bonuses, recorded
fit, cache namespaces, log names, timestamps and wire order. Reformat
the two affected modules to expose their scoring branches. Remove all
151 Ruff allowances for these files. Seventy-two tests passed and 96
serialized receipts matched after excluding only their live timestamp.

### ADR 8. Keep artifact and evidence hashes distinct

State snapshots and production surfaces now resolve revision headers and
the 2,000-character fallback from runtime_identity. The production engine
uses the full artifact hash for receipt prefixes. Keep the existing
JSON-only evidence hash strict. Artifact hashes accept date-like inputs
via string fallback. Twenty-eight tests passed, including Unicode, explicit
headers, prefix lengths, golden surfaces and receipt identities.

### ADR 9. One technique library per match operation

Read and validate the library once for a nonempty set of frames. Do not
cache between requests. Two three-frame calls previously loaded six
times and now load twice. Import the existing matcher under its tested
name instead of forwarding the same arguments. The combined technique,
warning and board regression run passed 78 tests.

### ADR 10. Own findings and gaps at the producing boundary

Prompt guardrails own the common finding envelope. Vision observation
owns missing-evidence rows. Both board consumers use the same rule.
Share lock normalization, list copying and empty-mapping defaults without
changing optional mapping or string coercion. The focused 78-test run
covered these caller migrations and the Ruff ratchet showed no increases.

### ADR 11. Centralize record timestamps and command serialization

All identical ISO UTC record timestamps use runtime.provenance. Keep
filename stamps and custom date formats local. Graph writers share
bounded YAML output in structured_io, with separate file-only and
echoing entry points. Five mapping wrappers now use one command loader. A direct alias to
load_mapping changed nested field types and failed mypy in all five callers.
The command boundary preserves dynamic fields and the stricter loader
continues to expose object values. The unchanged mypy ratchet passed. The registry re-exports receipt_dir.
Twenty checks passed for command output, adapters and bounded writes.
The public definition scan covered all 158 original modules.
