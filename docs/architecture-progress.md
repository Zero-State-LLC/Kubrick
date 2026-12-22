# Kubrick architecture guide

Start with the [ownership map](#ownership-map) to locate a rule or the
[change guide](#change-guide-and-remaining-work) to plan an edit.
The decision records explain why similar-looking rules sometimes stay separate.

## Results at merge

[PR #161](https://github.com/Zero-State-LLC/Kubrick/pull/161) merged into
`main` at [2b11267](https://github.com/Zero-State-LLC/Kubrick/commit/2b1126719588683bde770a4566f0bcdc6ac36ad8).
The comparison counts the production source once, excluding the generated mirror.

| Static measure | Before | At merge |
|---|---:|---:|
| Production Python modules | 158 | 161 |
| Runtime import edges | 400 | 442 |
| Groups of modules in runtime cycles | 4 | 0 |
| Groups of identical top-level function bodies | 26 | 4 |

More modules import the rule owner directly. This increased the number of
edges while removing circular dependencies. Two pairs of modules still
reference each other for type checking. The runtime check excludes those
imports and cannot detect cycles created by dynamic loading.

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

- Completed character, reference, frame, cast, join and scalar migrations.
  Removed runtime import cycles detected in the baseline.
- Reviewed matching timestamps, hashes, findings, mapping and output helpers.
  See the decision records below for the boundaries retained.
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
filename stamps and custom date formats local. Graph writers call write_text_bounded directly, preserving separate
file-only and echoing entry points. Five mapping wrappers now use one command loader. A direct alias to
load_mapping changed nested field types and failed mypy in all five callers.
The command boundary preserves dynamic fields and the stricter loader
continues to expose object values. The unchanged mypy ratchet passed. The registry re-exports receipt_dir.
Twenty checks passed for command output, adapters and bounded writes.
The public definition scan covered all 158 original modules.

## Change guide and remaining work

| Change | Start here | Keep separate |
|---|---|---|
| A new storyboard field | plan.storyboard for reading, planning_fields for transport, matching schema for validation | JEV scope reads authored labels only. An empty cast explicitly clears people. |
| New CLI operation | Manifest, intent_router, CLI and mcp_operations | MCP validates its allowed calls and tokens. Keep process timeouts distinct from judge retry policy. |
| A lock warning | lock_evidence and reference_scope | lock_carriers checks rendered text. Never render again from a warning. |
| Filmmaker review | filmmaker_review for evidence and filmmaker_review_html for escaped presentation | The HTML is a portable report. It has no separate state store or component framework. |
| Runtime outputs | project_context, caller_paths, artifact_paths and io_safety | Caller cwd and a pinned project have different write permissions. Preserve protected skill locations. |
| Telemetry | telemetry_events for fields, telemetry_store for consent and the bounded SQLite queue, telemetry for HTTPS delivery | Consent scopes and credentials stay outside diagnostics. Do not merge telemetry retries with JevUnreachable. |
| Cache and receipt changes | Retrieval policy and registry scoring in corpus, runtime_identity for compilation | Registry route bonuses, recorded fit and lexical-only ranking have different cache contracts. Board embeddings live on a backend instance. |
| Distribution | sync_hub for Hermes, host_install_payload for the portable allowlist and revision inventory | The two packages deliberately ship different contents. Do not edit the generated mirror. |

### Deferred decisions and residuals

- Preserve the separate meaning of duration overrides in retiming and
  drift warnings. Owner confirmation and versioned fixtures are needed
  before broadening accepted values or changing default clocks.
- Keep load_mapping aliases with script-facing signatures. Bounded
  structured reads enforce a different path and error contract. Changing
  missing-file and falsey-document handling requires a migration decision.
- Retain local YAML output functions where commands differ on printing,
  file creation and error reporting. Matching stdout and timestamp calls
  alone do not justify a new infrastructure layer.
- Telemetry destination, new permissions, external judge calibration,
  changing acceptance thresholds, host publishing and breaking receipt
  changes remain outside this migration.
- Static analysis does not prove absence of dynamically loaded cycles or
  identify every duplicate business rule. Re-run the graph and inspect
  call sites when moving dynamic dispatch. Compare fixture output before
  approving changes to receipt hashes, scoring or evidence.

### ADR 12. Keep executable architecture checks with the tests

A single test setup selects the checkout. The production graph started
with 400 runtime edges and four cyclic groups involving 24 modules. It
now has no runtime cycles. More direct edges are expected
because consumers import the rule owner instead of an orchestration module.
Matching top-level function bodies fell from 26 groups to four. Adapter
load and compiler read preserve separate typed APIs around load_structured.
Compiler and visual QA run commands each use their own module ROOT. A
shared subprocess abstraction would add a dependency for one standard
library call without removing a decision from either caller.

The 56-output planning comparison and 96-receipt comparison supplement
the tests. Independent checks compare the original tree with the candidate.
No third-party review or remote approval is implied.

### ADR 13. Preserve the bounded writer audit at each command

The full audit rejected indirect file writes and a dynamic YAML import.
Restore direct write_text_bounded calls and the static dependency import.
Leave the audit and manifest unchanged. The remaining two pairs of YAML
writer bodies have direct call-site requirements. The two audit failures
and both serialization tests passed after this correction.
