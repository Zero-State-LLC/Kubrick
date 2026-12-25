# Kubrick scripts rewrite report

Date: 2026-12-25. Scope: the 117 Python files in the rewrite list. Python
originals were left unchanged. Callers, workflows, and entry points were not
switched. `humor_rsi.py`, `llm_client.py`, `visual_rsi.py`, and
`jchain_runner.py` were not edited. Nothing was deleted, posted, spent, or
merged.

The earlier inventory already had 13 Blood rewrites and 9 Rust rewrites.
None of those paths are in this list, so none were redone.

Blood ports live under `rewrites/kubrick-scripts/blood/ports/`. They share
`blood/lib/` and call `rust/utf8ops` because Blood 0.1.0 re-encodes raw
UTF-8 bytes when a string is built one character at a time.

Verification compared each finished port with its Python original on the
live tree and on copied inputs. Checks covered stdout, stderr where the
original writes it, exit code, and written files. `--help` alone was not
treated as done.

## Counts

- Rewritten in Blood: 9
- Rewritten in Rust: 0
- Not rewritten: 108

## Blood (9)

### `scripts/check_workflows.py` -> `blood/ports/check_workflows.blood`

Verified: live tree PASS; copied `--root` trees for a clean workflow dir,
missing `.github/workflows`, `deploy-worker.yml`, `name: pin release`, and a
Noema body comment. stdout, stderr, and exit code matched.

### `scripts/check_doc_links.py` -> `blood/ports/check_doc_links.blood`

Verified: live tree `doc links: PASS (226 files)`; copied tree with missing
`missing.md` and `no.jpg`. stdout and exit code matched. The Blood port is
slow because UTF-8 slices go through `utf8ops`.

### `scripts/check_deps.py` -> `blood/ports/check_deps.blood`

Verified: live tree DEGRADED report, exit 3. stdout, stderr, and exit code
matched. The port still asks Python whether `yaml` and `jsonschema` import,
because that is the original observation.

### `scripts/audit_anti_slop.py` -> `blood/ports/audit_anti_slop.blood`

Verified: `--json` and plain text on the Hermes eval phrases for gates N, O,
P, Q, R, S, U, W, a clean sentence, and `--input` on a copied file. stdout
and exit code matched.

### `scripts/validate_pattern_corpus.py` -> `blood/ports/validate_pattern_corpus.blood`

Verified: live tree PASS with 53 patterns; copied `--root` tree with an
incomplete sidecar. stdout and exit code matched.

### `scripts/list_receipts.py` -> `blood/ports/list_receipts.blood`

Verified: missing `--root` gives NOT_COMPUTABLE and exit 4; copied receipts
dir with one JSON receipt. stdout and exit code matched, including
`sort_keys=True` field order.

### `scripts/check_no_new_em_dash.py` -> `blood/ports/check_no_new_em_dash.blood`

Verified: live `--base origin/main` and `--all` PASS; copied git repo whose
tracked `note.md` contains U+2014. stdout, stderr, and exit code matched.

### `scripts/audit_release_version.py` -> `blood/ports/audit_release_version.blood`

Verified: live tree READY report; `--output` plus `--strict` wrote the same
JSON file bytes. stdout and exit code matched.

### `scripts/validate_manifest.py` -> `blood/ports/validate_manifest.blood`

Verified: live tree PASS; copied tree with `VERSION` set to `9.9.9`. stdout,
exit code, and `--output` file bytes matched, including the trailing newline
Python writes.

## Rust (0)

No listed script was finished as a Rust port. `rust/utf8ops.rs` is a helper
for the Blood ports, not a rewrite of a listed Python file.

## Not rewritten (108)

Each remaining file still needs its own faithful port and copied-input
verification. Reasons below are specific to the current Blood 0.1.0 surface
and to the Python behavior that a port must reproduce.

- `scripts/adapt_grok_imagine.py`: wrapper that re-invokes `adapt_provider.py` through `sys.executable`; the provider adapter itself is not ported
- `scripts/adapt_keyframe.py`: library adapter, 489 lines, no CLI main; needs a function-level harness
- `scripts/adapt_provider.py`: provider packet builder with YAML load/dump and argparse
- `scripts/artifact_paths.py`: library that creates `out/kubrick` dirs and emits structured diagnostics
- `scripts/audio_screen_locks.py`: prompt-lock library, no CLI main
- `scripts/audit_corpus_coverage.py`: corpus audit with JSON sidecars, catalog parsing, Unicode, and a written report
- `scripts/audit_symbolic_structure.py`: loads YAML/JSON packets through `structured_io` and writes JSON
- `scripts/board_image_gate.py`: board image gate with nested helpers and receipt writes
- `scripts/board_pixels.py`: pixel library, no CLI main
- `scripts/board_qc.py`: board QC CLI with YAML/JSON artifacts
- `scripts/board_vision.py`: vision helper library, no CLI main
- `scripts/brief_constraints.py`: brief-lock library used by compile; regex and carried fields
- `scripts/build_grok_review_bundle.py`: copies packets and writes PyYAML `safe_dump` files
- `scripts/build_model_adapter_packet.py`: adapter packet CLI with YAML dump
- `scripts/build_motif_graph.py`: graph builder with YAML dump, regex tokens, and leakage checks
- `scripts/build_visual_correction_packet.py`: YAML load/dump correction packet
- `scripts/caller_paths.py`: path-flag rewrite library, no CLI main
- `scripts/capability_caps.py`: provider capability library, no CLI main
- `scripts/check_hub_sync.py`: regenerates the hub with `sync_hub_skill.sh` and byte-compares trees
- `scripts/check_lint_ratchet.py`: runs `ruff` and `mypy` and compares a JSON baseline
- `scripts/check_repeatability.py`: runs `kubrick.py compile` twice and hashes YAML/JSON artifacts
- `scripts/cinematic_project_state.py`: project-state library, no CLI main
- `scripts/closed_loop_visual_qa.py`: visual QA CLI with YAML/JSON reports
- `scripts/compare_frame_state.py`: frame-state compare CLI
- `scripts/compare_visual_observation.py`: observation compare with SHA-256 report ids and JSON
- `scripts/compile_brief.py`: brief compile library, no CLI main
- `scripts/continuity_locks.py`: continuity lock library, no CLI main
- `scripts/design_surface.py`: surface runner over `production_surface.run`
- `scripts/diagnostics.py`: diagnostic emit library, no CLI main
- `scripts/drift_registry.py`: drift registry library, no CLI main
- `scripts/edit_route.py`: edit-route library, no CLI main
- `scripts/extract_forge_signals.py`: forge-signal CLI
- `scripts/film_grammar.py`: film-grammar library, no CLI main
- `scripts/framing.py`: framing library, no CLI main
- `scripts/generate_design_spec.py`: design-spec CLI
- `scripts/govern_correction_iteration.py`: YAML dump plus SHA-256 iteration ids
- `scripts/graph_operators.py`: graph operator CLI
- `scripts/hold_scope.py`: hold-scope library, no CLI main
- `scripts/hold_vision.py`: hold-vision CLI
- `scripts/image_surface.py`: image surface runner
- `scripts/intent_router.py`: intent registry library, no CLI main
- `scripts/io_safety.py`: bounded path library, no CLI main
- `scripts/jev_client.py`: Jev client library, no CLI main
- `scripts/jev_gate.py`: Jev gate library, no CLI main
- `scripts/jev_holds.py`: Jev holds library, no CLI main
- `scripts/kubrick.py`: unified CLI dispatcher with dynamic imports
- `scripts/kubrick_compile.py`: compile pipeline CLI writing many YAML/JSON artifacts
- `scripts/kubrick_wizard.py`: interactive wizard CLI
- `scripts/layer_leakage.py`: layer-leakage library, no CLI main
- `scripts/lock_carriers.py`: lock-table library, no CLI main
- `scripts/manifest_contract.py`: manifest loader/validator library, no CLI main
- `scripts/mcp_kubrick_server.py`: MCP server, not a one-shot CLI
- `scripts/normalize_visual_observation.py`: YAML dump plus SHA-256 observation ids
- `scripts/plan_cues.py`: cue planner library, no CLI main
- `scripts/planning_fields.py`: planning-field library, no CLI main
- `scripts/production_artifacts.py`: production artifact library, no CLI main
- `scripts/production_engine.py`: production engine library, no CLI main
- `scripts/production_surface.py`: production surface library, no CLI main
- `scripts/prompt_action.py`: prompt-action library, no CLI main
- `scripts/prompt_lint.py`: prompt-lint library, no CLI main
- `scripts/prompt_text.py`: prompt-text library, no CLI main
- `scripts/propagate_graph_state.py`: graph-state CLI
- `scripts/propose_pattern_evolution.py`: proposal-only evolution CLI
- `scripts/provenance.py`: provenance library, no CLI main
- `scripts/provider_capabilities.py`: provider capability library, no CLI main
- `scripts/provider_limits.py`: provider limit library, no CLI main
- `scripts/record_pattern_outcome.py`: YAML dump plus SHA-256 receipt ids
- `scripts/ref_pack.py`: reference-pack library, no CLI main
- `scripts/reference_lint.py`: reference-lint library, no CLI main
- `scripts/retime_plan.py`: retime CLI
- `scripts/retrieve_symbolic_patterns.py`: retrieval CLI with corpus reads
- `scripts/retrieve_symbolic_patterns_registry.py`: registry retrieval CLI
- `scripts/run_hermes_evals.py`: runs many Python scripts and writes `out/kubrick/eval-report.json`
- `scripts/runtime_deps.py`: import-availability library, no CLI main
- `scripts/runtime_identity.py`: runtime identity library, no CLI main
- `scripts/script_surface.py`: script surface runner
- `scripts/sequence_adapt.py`: sequence adapter library, no CLI main
- `scripts/shot_plan.py`: shot-plan library, no CLI main
- `scripts/spend_plan.py`: spend-plan library, no CLI main
- `scripts/spend_safety.py`: spend-safety library, no CLI main
- `scripts/start_frame_gate.py`: start-frame gate library, no CLI main
- `scripts/storyboard_prompts.py`: storyboard prompt library, no CLI main
- `scripts/structured_io.py`: JSON/YAML mapping loader library, no CLI main
- `scripts/surface_common.py`: shared surface compiler library, no CLI main
- `scripts/surface_compilers.py`: surface compiler library, no CLI main
- `scripts/surface_design.py`: design surface compiler library, no CLI main
- `scripts/surface_design_extra.py`: extra design surface library, no CLI main
- `scripts/surface_image.py`: image surface compiler library, no CLI main
- `scripts/surface_script.py`: script surface compiler library, no CLI main
- `scripts/surface_script_extra.py`: extra script surface library, no CLI main
- `scripts/surface_video.py`: video surface compiler library, no CLI main
- `scripts/symbolic_ledger.py`: symbolic ledger CLI with YAML
- `scripts/take_ledger.py`: take ledger CLI
- `scripts/take_qc.py`: take QC library, no CLI main
- `scripts/take_select.py`: take select library, no CLI main
- `scripts/telemetry.py`: telemetry CLI adapter over `telemetry_cli`
- `scripts/translate_motif_graph.py`: YAML dump translator CLI
- `scripts/validate_artifact.py`: jsonschema Draft validator; jsonschema is not installed here and the original exits on that import
- `scripts/validate_hermes_skill.py`: uses CPython `ast.parse` on every `scripts/*.py` file
- `scripts/value_coerce.py`: coercion library, no CLI main
- `scripts/version_surfaces.py`: version-surface library used by the release audit; the CLI wrapper was ported, this module was not
- `scripts/video_cues.py`: video cue CLI
- `scripts/video_cut_qa.py`: cut QA CLI
- `scripts/video_packet_bridge.py`: video packet library, no CLI main
- `scripts/video_prep_common.py`: video prep library, no CLI main
- `scripts/video_runbook.py`: video runbook CLI
- `scripts/video_surface.py`: video surface runner
- `scripts/vision_observe.py`: vision observe CLI

## Blood limits that blocked the remaining ports

- No JSON, YAML, regex, hashlib, or argparse in the Blood runtime. Helpers
  cover a JSON subset. PyYAML `safe_dump` byte matching is still open.
- `str + str` typechecks and then fails in `llc`.
- Building a string one byte at a time re-encodes UTF-8, so slices go
  through `utf8ops`.
- `file_open` typechecks and is missing from the runtime archive.
- argparse error text was matched only on the finished ports' exercised
  cases.

## How to rebuild

See `rewrites/kubrick-scripts/README.md`.
