# Kubrick src/tools rewrite report

Date: 2026-12-25

Scope: the 62 Python files listed for this pass (`src/kubrick/` and `tools/`). Python originals were left unchanged. Callers, workflows, and entry points were not switched. `humor_rsi.py`, `llm_client.py`, `visual_rsi.py`, and `jchain_runner.py` were not edited. Nothing was deleted, posted, spent, or merged.

The earlier inventory already rewrote `tools/board_calibration/gate_metrics.py` in Blood. That file is not in this list and was not redone.

Blood compiler: `seed` 0.1.0 with `libblood_runtime_blood.a`. Build a port with `rewrites/kubrick-src/build_blood.sh <port-dir> <out-bin>`. Shared helpers live in `rewrites/kubrick-src/lib/`.

Verification compared stdout, stderr, exit code, and written files against the Python original on copied inputs. Matching only compile, no-args, or `--help` was not treated as done.

## Counts

- Rewritten in Blood: 7
- Rewritten in Rust: 0
- Not rewritten: 55

## Blood (7)

### `src/kubrick/gates/audit_anti_slop.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/gates/audit_anti_slop/main.blood`
Verification: 11 of 11 cases matched stdout, stderr, and exit code. Cases: `--json` for gates N, P, Q, R, S, U, W; a clean sentence; text-mode FAIL and PASS; `--input` file. Multi-match evidence lists matched Python `re.finditer` order.

### `src/kubrick/runtime/check_workflows.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/check_workflows/main.blood`
Verification: 3 of 3 cases matched stdout, stderr, and exit code. Cases: default repo root PASS; copied `.github/workflows` PASS; copied tree plus `deploy.yml` FAIL with the same stderr lines.

### `src/kubrick/corpus/validate_pattern_corpus.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/corpus/validate_pattern_corpus/main.blood`
Verification: default repo corpus PASS matched stdout and exit code (`pattern_count` 53, empty errors). Invalid-JSON error text is not claimed; that path was not used as a done criterion.

### `src/kubrick/runtime/list_receipts.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/list_receipts/main.blood`
Verification: 2 of 2 cases matched stdout and exit code. Cases: missing root (`NOT_COMPUTABLE`, exit 4); copied receipts directory with two JSON files, including a missing `receipt_id` falling back to the filename stem. Output used `json.dumps(..., indent=2, sort_keys=True)`.

### `src/kubrick/gates/audit_symbolic_structure.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/gates/audit_symbolic_structure/main.blood`
Verification: 3 of 3 cases matched stdout and exit code. Cases: valid JSON packet PASS; packet with empty `causal_actions` FAIL; the same valid packet as PyYAML. `--output` write path was not required for these cases.

### `src/kubrick/qc/normalize_visual_observation.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/qc/normalize_visual_observation/main.blood`
Verification: 2 of 2 cases matched stdout, written YAML, and exit code. Cases: JSON input with default confidence; YAML input with `--confidence 0.5`. `observation_id` matched the Python SHA-256 prefix, including the `max(0, min(1, confidence))` int clamp at 0 and 1.

### `src/kubrick/qc/build_visual_correction_packet.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/qc/build_visual_correction_packet/main.blood`
Verification: 3 of 3 cases matched stdout or written YAML and exit code. Cases: report plus adapter written to a file; report only printed to stdout; `NOT_COMPUTABLE` report exit 1. Long `instruction` wrapping matched PyYAML `safe_dump(..., sort_keys=False)`.

## Rust (0)

No listed file was rewritten in Rust in this pass. Blood reproduced the seven ports above. Remaining files were left unported rather than given an unverified Rust stand-in.

## Not rewritten (55)

Each path below is still Python-only. The reason is why a faithful Blood or Rust port was not finished and verified in this pass.

- `src/kubrick/adapters/adapt_grok_imagine.py`: thin subprocess wrapper around `scripts/adapt_provider.py`; a port must inherit child stdio and exit code. Not verified.
- `src/kubrick/adapters/adapt_provider.py`: 410-line YAML provider adapter with Kubrick prompt helpers. Not ported or verified.
- `src/kubrick/adapters/build_model_adapter_packet.py`: YAML packet builder with Kubrick imports. Not ported or verified.
- `src/kubrick/adapters/translate_motif_graph.py`: YAML graph translator. Not ported or verified.
- `src/kubrick/cli.py`: unified CLI that dispatches subprocesses and telemetry. Not ported or verified.
- `src/kubrick/corpus/audit_corpus_coverage.py`: corpus audit with regex, Unicode normalization, and directory walks. Not ported or verified.
- `src/kubrick/corpus/build_motif_graph.py`: YAML graph builder with leakage and brief-constraint imports. Not ported or verified.
- `src/kubrick/corpus/propose_pattern_evolution.py`: proposal-only YAML/hash workflow. Not ported or verified.
- `src/kubrick/corpus/record_pattern_outcome.py`: YAML/hash receipt writer. Not ported or verified.
- `src/kubrick/corpus/retrieve_symbolic_patterns.py`: retrieval with YAML, regex, datetime, and hashes. Not ported or verified.
- `src/kubrick/corpus/retrieve_symbolic_patterns_registry.py`: registry retrieval with YAML, datetime, and hashes. Not ported or verified.
- `src/kubrick/corpus/symbolic_ledger.py`: 458-line YAML ledger CLI. Not ported or verified.
- `src/kubrick/gates/board_image_gate.py`: 465-line board gate with datetime and Kubrick vision imports. Not ported or verified.
- `src/kubrick/gates/board_qc.py`: 364-line board QC gate. Not ported or verified.
- `src/kubrick/plan/kubrick_compile.py`: compiler using YAML, jsonschema, and subprocesses. Not ported or verified.
- `src/kubrick/plan/propagate_graph_state.py`: YAML graph-state propagation. Not ported or verified.
- `src/kubrick/plan/retime_plan.py`: 423-line retime planner. Not ported or verified.
- `src/kubrick/plan/take_ledger.py`: 405-line take ledger. Not ported or verified.
- `src/kubrick/providers/video_cues.py`: 366-line video cue planner. Not ported or verified.
- `src/kubrick/providers/video_runbook.py`: 347-line video runbook. Not ported or verified.
- `src/kubrick/qc/closed_loop_visual_qa.py`: YAML QA loop with subprocesses and hashes. Not ported or verified.
- `src/kubrick/qc/compare_frame_state.py`: storyboard continuity compare with YAML/JSON intake and path policy. Not ported or verified.
- `src/kubrick/qc/compare_visual_observation.py`: fidelity compare with YAML/JSON, SHA-256, and prompt labels. Not ported or verified.
- `src/kubrick/qc/govern_correction_iteration.py`: YAML correction governor with SHA-256 and diagnostics. Not ported or verified.
- `src/kubrick/qc/hold_vision.py`: 284-line hold-vision YAML tool. Not ported or verified.
- `src/kubrick/qc/video_cut_qa.py`: prep-only cut QA that emits shell-quoted ffmpeg commands. Not ported or verified.
- `src/kubrick/qc/vision_observe.py`: 423-line vision observer. Not ported or verified.
- `src/kubrick/runtime/audit_release_version.py`: release audit over many version surfaces and regexes. Not ported or verified.
- `src/kubrick/runtime/build_grok_review_bundle.py`: YAML bundle writer with path-safety copies. Not ported or verified.
- `src/kubrick/runtime/check_deps.py`: imports Python modules to report PyYAML/jsonschema availability. A Blood/Rust binary would have to reproduce that Python import check. Not ported or verified.
- `src/kubrick/runtime/check_hub_sync.py`: hub mirror check that runs the generator and compares trees. Not ported or verified.
- `src/kubrick/runtime/check_lint_ratchet.py`: runs ruff/mypy and compares a baseline. Not ported or verified.
- `src/kubrick/runtime/check_no_new_em_dash.py`: git diff / ls-files scanner. Not ported or verified.
- `src/kubrick/runtime/check_repeatability.py`: compiles the canonical example twice through `scripts/kubrick.py`. Not ported or verified.
- `src/kubrick/runtime/extract_forge_signals.py`: 418-line YAML forge extractor. Not ported or verified.
- `src/kubrick/runtime/graph_operators.py`: 395-line YAML graph operators. Not ported or verified.
- `src/kubrick/runtime/kubrick_wizard.py`: interactive wizard with subprocess dispatch. Not ported or verified.
- `src/kubrick/runtime/mcp_kubrick_server.py`: MCP server. Not ported or verified.
- `src/kubrick/runtime/run_hermes_evals.py`: eval suite that subprocesses other Python scripts and writes `out/`. Not ported or verified.
- `src/kubrick/runtime/telemetry_cli.py`: telemetry CLI. Not ported or verified.
- `src/kubrick/runtime/validate_artifact.py`: jsonschema Draft 2020-12 validator; error messages must match jsonschema. Not ported or verified.
- `src/kubrick/runtime/validate_hermes_skill.py`: skill-contract validator using AST and regex. Not ported or verified.
- `src/kubrick/runtime/validate_manifest.py`: manifest validator over JSON-in-YAML and repo files. Not ported or verified.
- `src/kubrick/surfaces/design_surface.py`: thin wrapper over `production_surface.run`. Faithful behavior needs the production engine. Not ported or verified.
- `src/kubrick/surfaces/generate_design_spec.py`: design-spec generator. Not ported or verified.
- `src/kubrick/surfaces/image_surface.py`: thin wrapper over `production_surface.run`. Not ported or verified.
- `src/kubrick/surfaces/script_surface.py`: thin wrapper over `production_surface.run`. Not ported or verified.
- `src/kubrick/surfaces/video_surface.py`: thin wrapper over `production_surface.run`. Not ported or verified.
- `tools/board_calibration/gate_run.py`: board calibration runner with YAML, threads, and manifest loading. Not ported or verified.
- `tools/board_calibration/hold_vision_eval.py`: hold-vision eval with YAML and regex. Not ported or verified.
- `tools/board_calibration/identity.py`: DINOv2/OWLv2 scoring; needs PIL, torch, and transformers. Blood and a stdlib Rust port cannot reproduce that model inference faithfully. Not rewritten.
- `tools/board_calibration/judge_eval.py`: judge eval with threads and manifest loading. Not ported or verified.
- `tools/board_vision/health.py`: board-vision health check; `check` talks to a configured judge, `fail-closed` starts a local proxy. Live judge calls were not required for a verified port, and the port was not finished.
- `tools/board_vision/vlm_proxy.py`: threaded HTTP proxy. Not ported or verified.
- `tools/jev_adapter/health.py`: local fixture health check through `jev_client` and `judge_fixture`. Not ported or verified.

## Notes

Blood `match` on an enum copies `Vec` payloads, so JSON object updates rebuild the value instead of mutating in place. `system()` collides with the Blood runtime, so subprocess helpers use `popen`. PyYAML `safe_dump` writes sequence dashes at the parent key indent and wraps long scalars after a line exceeds width 80.

Python argparse usage and `--help` text were not reproduction targets. The verified cases exercised real inputs, outputs, exit codes, and written files.
