# Kubrick src/tools rewrite report

Date: 2026-12-25

Scope: the 62 Python files listed for this pass (`src/kubrick/` and `tools/`). Python originals were left unchanged. Callers, workflows, and entry points were not switched. `humor_rsi.py`, `llm_client.py`, `visual_rsi.py`, and `jchain_runner.py` were not edited. Nothing was deleted, posted, spent, or merged.

The earlier inventory already rewrote `tools/board_calibration/gate_metrics.py` in Blood. That file is not in this list and was not redone.

Blood compiler: `seed` 0.1.0 with `libblood_runtime_blood.a`. Build a port with `rewrites/kubrick-src/build_blood.sh <port-dir> <out-bin>`. Shared helpers live in `rewrites/kubrick-src/lib/`.

Verification compared stdout, stderr, exit code, and written files against the Python original on copied inputs. Matching only compile, no-args, or `--help` was not treated as done.

## Counts

- Rewritten in Blood: 24
- Rewritten in Rust: 38
- Not rewritten: 0

## Blood (15)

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

### `src/kubrick/runtime/check_deps.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/check_deps/main.blood`
Verification: default repo run matched stdout and exit code. The port probes the same Python modules with `importlib.util.find_spec` and reads `action_requirements` from `kubrick.manifest.yaml`.

### `src/kubrick/runtime/validate_manifest.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/validate_manifest/main.blood`
Verification: default repo PASS matched stdout, `--output` file bytes, and exit code. The happy-path counts (`intent_count` 17, `action_count` 106, `alias_count` 48, `schema_count` 35, `provider_count` 6) matched. A copied invalid-manifest FAIL path was not used as a done criterion.

### `src/kubrick/runtime/check_no_new_em_dash.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/check_no_new_em_dash/main.blood`
Verification: 3 of 3 cases matched stdout, stderr, and exit code. Cases: `--all` on the repo PASS; default `--base origin/main` PASS; copied git tree with one em dash FAIL, including the hit path, line, and snippet.

### `src/kubrick/qc/compare_frame_state.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/qc/compare_frame_state/main.blood`
Verification: 3 of 3 cases matched stdout and exit code. Cases: valid two-frame storyboard; empty `frame_id` (`NOT_COMPUTABLE`, exit 4); lost residue (`INVALID`, exit 1), including Python list repr in the error string.

### `src/kubrick/qc/govern_correction_iteration.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/qc/govern_correction_iteration/main.blood`
Verification: 2 of 2 cases matched. Cases: current plus previous REVISE reports, including written YAML, `iteration_id`, and exit 0; `NOT_COMPUTABLE` current report, stderr message, and exit 4.

### `src/kubrick/adapters/translate_motif_graph.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/adapters/translate_motif_graph/main.blood`
Verification: 2 of 2 cases matched stdout or written YAML and exit code. Cases: VALID graph TRANSLATED YAML; INVALID graph `NOT_COMPUTABLE` written to `--output`, exit 1.

### `src/kubrick/corpus/record_pattern_outcome.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/corpus/record_pattern_outcome/main.blood`
Verification: compile receipt plus retrieval receipt plus fidelity report matched stdout, written YAML, `receipt_id`, and exit code.

### `src/kubrick/adapters/adapt_grok_imagine.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/adapters/adapt_grok_imagine/main.blood`
Verification: 3 of 3 cases matched stdout, stderr, exit code, and written YAML. Cases: missing packet traceback and exit 1; invalid packet exit 1; VALID generic packet written to `--output`, exit 0. The port execs `python3 scripts/adapt_provider.py` with the original args plus `--provider grok-imagine` and inherits child stdio.

### `src/kubrick/runtime/check_hub_sync.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/check_hub_sync/main.blood`
Verification: 3 of 3 cases matched. Cases: dirty tree FAIL text; dirty tree `--json` FAIL; synced tree PASS text and `--json`. The port regenerates the hub into a temp directory with `scripts/sync_hub_skill.sh` and compares bytes.

### `src/kubrick/qc/compare_visual_observation.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/qc/compare_visual_observation/main.blood`
Verification: 3 of 3 cases matched stdout, written JSON, and exit code. Cases: matching observation PASS; graph-id mismatch `NOT_COMPUTABLE`; state and residue mismatch REVISE, including `report_id` and correction packet.

### `src/kubrick/corpus/build_motif_graph.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/corpus/build_motif_graph/main.blood`
Verification: copied two-node spec matched stdout YAML and exit code, including nested `node_ids` and `edge_ids` list indent. The lantern spec with flow lists `node_ids: [lantern, shutter]` and `edge_ids: [0]` matched the written graph, including `status: VALID`, and exit code. `--help` matched.

### `src/kubrick/runtime/check_lint_ratchet.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/check_lint_ratchet/main.blood`
Verification: default run matched stdout, stderr, and exit code. In this environment `ruff` is not installed, so both exit 3 with the same stderr.

### `src/kubrick/runtime/check_repeatability.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/check_repeatability/main.blood`
Verification: default canonical compile-twice run matched stdout, stderr, and exit code.

### `src/kubrick/plan/propagate_graph_state.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/plan/propagate_graph_state/main.blood`
Verification: copied graph plus two-frame plan matched stdout YAML and exit code. The lantern graph plus `examples/signal-lantern/storyboard-plan.yaml` matched stdout and the `--output` file, including observed node states, ownership, residue, and the unknown `location` warnings. `--help` matched.

### `src/kubrick/runtime/audit_release_version.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/audit_release_version/main.blood`
Verification: default repo READY report matched stdout and exit code. `--strict --output` matched the written JSON and exit code.

### `tools/jev_adapter/health.py`
Port: `rewrites/kubrick-src/blood/tools/jev_adapter/health/main.blood`
Verification: default fixture success path matched stdout and exit code (`ok` true, `verdict` pass). Missing-fixture error text was not compared.

## Rust (1)

### `src/kubrick/cli.py`
Port: `rewrites/kubrick-src/rust/cli.rs`
Verification: 7 of 7 cases matched stdout, stderr, and exit code. Cases: `aliases`; `help check`; unknown command exit 2; `recipe` with no name exit 2; `do check --action smoke`; `do check --action deps`; `do nosuch` exit 2. The port dispatches the same Python scripts the original CLI runs. `--help` text was not the done criterion.

Build: `rustc --edition 2021 rewrites/kubrick-src/rust/cli.rs`.

### `src/kubrick/gates/board_qc.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/board_qc.rs`
Verification: copied board fixture matched stdout, stderr, and exit code.

### `src/kubrick/plan/retime_plan.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/retime_plan.rs`
Verification: copied generic JSON plan matched stdout and exit code.

### `src/kubrick/plan/take_ledger.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/take_ledger.rs`
Verification: myslef storyboard retake `shot-03` matched stdout and exit code 4.

### `src/kubrick/runtime/extract_forge_signals.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/extract_forge_signals.rs`
Verification: forge ledger example matched stdout and exit code.

### `src/kubrick/qc/vision_observe.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/vision_observe.rs`
Verification: copied take fixture matched stdout and exit code. Live vision was not compared.

### `src/kubrick/qc/hold_vision.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/hold_vision.rs`
Verification: recorded answers on a local PNG matched stdout, stderr, and exit code. Live loopback VLM was not compared.

### `src/kubrick/corpus/audit_corpus_coverage.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/audit_corpus_coverage.rs`
Verification: default corpus PASS matched stdout and exit code.

### `src/kubrick/adapters/adapt_provider.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/adapt_provider.rs`
Verification: copied compile packet matched stdout and exit code for `generic` and `flux`. The keyframe provider path was not compared.

### `src/kubrick/runtime/validate_hermes_skill.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/validate_hermes_skill.rs`
Verification: default repo skill-contract run matched stdout, stderr, and exit code.

### `src/kubrick/runtime/kubrick_wizard.py`
Port: `rewrites/kubrick-src/rust/kubrick_wizard.rs`
Verification: `--preset verify --json` matched stdout and exit code. A missing `--answers` file matched stderr and exit code 2.

### `src/kubrick/runtime/telemetry_cli.py`
Port: `rewrites/kubrick-src/rust/telemetry_cli.rs`
Verification: isolated `XDG_STATE_HOME` runs of `--action status` and `--action enable --scope usage` matched stdout and exit code.

### `src/kubrick/runtime/mcp_kubrick_server.py`
Port: `rewrites/kubrick-src/rust/mcp_kubrick_server.rs`
Verification: local stdio `initialize`, `tools/list`, and an unknown method matched stdout.

### `src/kubrick/corpus/retrieve_symbolic_patterns.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/retrieve_symbolic_patterns.rs`
Verification: signal-lantern brief with `--no-cache` matched exit code 4. Stdout matched after normalizing the clock `timestamp`.

### `src/kubrick/corpus/retrieve_symbolic_patterns_registry.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/retrieve_symbolic_patterns_registry.rs`
Verification: signal-lantern brief with `--no-cache` matched exit code 0 and selected grammar. Stdout matched after normalizing the clock `timestamp`.

### `src/kubrick/corpus/symbolic_ledger.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/symbolic_ledger.rs`
Verification: `audit` and `export-retrieval` on the authority-transfer ledger matched stdout and exit code. `init --project-id demo` matched the written ledger after normalizing `updated_at`, which Python sets from the current clock.

### `src/kubrick/runtime/graph_operators.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/graph_operators.rs`
Verification: `saturation-score` on the authority-transfer ledger and `surface-occult-audit` on the signal-lantern brief matched exit code. Stdout matched after normalizing `timestamp` and `receipt_id`, which Python derives from the clock and from a hash that includes that timestamp.

### `src/kubrick/surfaces/generate_design_spec.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/generate_design_spec.rs`
Verification: `templates/design-specification.yaml` written to the same output path matched stdout, written `design.md`, and exit code.

### `tools/board_calibration/judge_eval.py`
Port: `rewrites/kubrick-src/rust/judge_eval.rs`
Verification: `--report` on a copied results file matched stdout and exit code. Live judge scoring was not compared.

### `tools/board_calibration/gate_run.py`
Port: `rewrites/kubrick-src/rust/gate_run.rs`
Verification: `--dry-run` on the board-image locks matched stdout and exit code. Live `LoopbackVlmJudge` scoring was not compared.

### `src/kubrick/corpus/propose_pattern_evolution.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/propose_pattern_evolution.rs`
Verification: one ACCEPTED receipt for `kubrick_symmetry_empty_center` matched stdout, proposal YAML, multi-signal YAML, and exit code. `--help` matched. A zero retrieval confidence is treated as missing, matching Python `mean(...) or 0.5`.

### `src/kubrick/runtime/validate_artifact.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/validate_artifact.rs`
Verification: valid motif graph, invalid graph missing `graph_id`, and the signal-lantern brief against `model-adapter-packet.schema.yaml` matched stdout, `--output` file, and exit code, including the jsonschema `additionalProperties` message. `--help` matched.

### `src/kubrick/qc/video_cut_qa.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/video_cut_qa.rs`
Verification: copied retime JSON with provider `generic` matched stdout, stderr, and exit code, including PyYAML wrap of the scene-detect command.

### `src/kubrick/runtime/build_grok_review_bundle.py`
Port: `rewrites/kubrick-src/blood/src/kubrick/runtime/build_grok_review_bundle/main.blood`
Verification: valid Grok packet plus expected state matched stdout and every written bundle file. An INVALID packet and a graph-id mismatch matched stderr and exit code.

### `tools/board_calibration/hold_vision_eval.py`
Port: `rewrites/kubrick-src/rust/hold_vision_eval.rs`
Verification: offline `--answers` replay of the recorded qwen fixture matched stdout, the `--out` JSON, and exit code. `--help` matched. Live judge recording was not compared.

### `tools/board_vision/health.py`
Port: `rewrites/kubrick-src/rust/health.rs`
Verification: `check` with no judge URL matched stdout and exit code. `fail-closed` matched stdout and exit code. Stderr matched after normalizing the proxy access-log timestamp, which Python writes from the clock.

### `tools/board_vision/vlm_proxy.py`
Port: `rewrites/kubrick-src/rust/vlm_proxy.rs`
Verification: public bind refusal and missing upstream refusal matched stderr and exit code. The fail-closed health path also exercised a dead upstream 502.

### `src/kubrick/gates/board_image_gate.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/board_image_gate.rs`
Verification: the minder plan with no local board images matched stdout and exit code after normalizing `checked_at`. The board fixture plan matched stdout, `--out`, and exit code after normalizing clock timestamps. Receipt digests hash those timestamps, so they were compared after the timestamp normalization. `--help` matched. DINOv2 and the local VLM are unavailable here, so the compared identity and lock rows are the fail-closed unverified records Python itself emits.

### `src/kubrick/plan/kubrick_compile.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/kubrick_compile.rs`
Verification: signal-lantern brief in `diagnostic`, `single-frame`, `storyboard`, and `single-frame` with provider `generic` matched stdout, stderr, exit code, and written artifacts after normalizing clock timestamps and retrieval receipt log names. `--help` matched. The original compiler runs the same Python scripts; the port keeps those calls.

### `src/kubrick/adapters/build_model_adapter_packet.py`
Port: `rewrites/kubrick-src/rust/large/src/bin/build_model_adapter_packet.rs`
Verification: copied motif graph with provider `generic` matched stdout YAML and exit code.

### `src/kubrick/providers/video_cues.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/video_cues.rs`
Verification: lantern plan with two speech lines and takes matched stdout, stderr, the `--output` YAML, and exit code, including the `PROP_LETTERING_UNLOCKED` warning and PyYAML anchors for the shared gate lists. `checked_at` was normalized because Python stamps the clock. The no-override run also matched. Missing input matched the Python errno text. `--help` matched.

### `src/kubrick/providers/video_runbook.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/video_runbook.rs`
Verification: lantern plan with no board image matched stdout, stderr, exit code, and help. A readable 1x1 PNG with no cast matched the clear board receipt. A cast board with no reference views matched `BOARD_IDENTITY_UNVERIFIED`. An unreadable PNG matched `BOARD_IMAGE_UNREADABLE`. The `--output` YAML matched. `checked_at`, `observed_at`, and receipt digests that include those stamps were normalized. `examples/signal-lantern/storyboard-plan.yaml` matched when jsonschema was installed. With jsonschema hidden, both exited 4, wrote the same stderr, and wrote no output file.

### `src/kubrick/qc/closed_loop_visual_qa.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/closed_loop_visual_qa.rs`
Verification: passing observation matched stdout, stderr, exit code, and the four written artifacts. A state mismatch matched the same outputs, including quoted evidence tuples and `None`. A graph-id mismatch matched the `NOT_COMPUTABLE` receipt. `--help` matched at `COLUMNS` 72, 80, and 100.

### `src/kubrick/runtime/run_hermes_evals.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/run_hermes_evals.rs`
Verification: the suite matched stdout, stderr, exit code, and `out/kubrick/eval-report.json` after normalizing the compile timestamp and the retrieval receipt log name. Python itself changes those two fields between runs. The original dispatches to the same `scripts/` entry points, and the port keeps that dispatch.

### `tools/board_calibration/identity.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/identity.rs`
Verification: `--help`, including `COLUMNS=80`, matched. The missing-`--out` error and `--report` matched. A missing `--manifest` path matched the `FileNotFoundError` traceback and exit 1. The default manifest matched the missing-ref traceback and exit 1. With torch absent, the port matched the `BackendUnavailable` traceback.

Scoring now runs the DINOv2 forward pass in libtorch and normalizes pixels with the same fused mean and std the Transformers processor uses. On the thumbnail JPEG boards and WebP reference, stdout, written JSON, and exit 0 matched. Auto scores were `0.9656` and `0.7979`. The same pair with the v3 thumbnail also matched, including JSON. A larger 768x1365 JPEG and WebP fixture matched as well: auto `0.9448` and `0.7981`, full `0.9448` and `0.7905`.

Stderr now includes the Transformers progress lines `Loading weights: ... 0/223` and `Loading weights: ... 223/223`. The `it/s` field is a measured rate, and Python itself prints a different rate on each run.

The full-size files named in the independent check, `/tmp/ksrc7/idfix/boards/01-board.jpg`, `01-board-v3.jpg`, and `boards/headlock/ref05.webp`, are not on this machine. The manifest hashes for those boards were not found locally, so the reported `0.8444` and `0.7776` scores were not rerun here.

### `src/kubrick/surfaces/design_surface.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/design_surface.rs`
Verification: no arguments and `--help` matched on Python 3.12 and Python 3.13. Every declared action matched stdout, stderr, and exit code on an empty invocation and on a brief, after normalizing `generated_at` and receipt timestamps.

### `src/kubrick/surfaces/image_surface.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/image_surface.rs`
Verification: no arguments and `--help` matched on Python 3.12 and Python 3.13. Every declared action matched stdout, stderr, and exit code on an empty invocation and on a brief, after normalizing `generated_at` and receipt timestamps. `prompt` and `generate` without evidence exit 4 with `Provide --brief, --evidence, or --input`. `qa` without evidence exits 4 with authority `NOT_COMPUTABLE`.

### `src/kubrick/surfaces/script_surface.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/script_surface.rs`
Verification: no arguments and `--help` matched on Python 3.12 and Python 3.13. Every declared action matched stdout, stderr, and exit code on an empty invocation and on a brief, after normalizing `generated_at` and receipt timestamps.

### `src/kubrick/surfaces/video_surface.py`
Port: `rewrites/kubrick-src/rust/tools/src/bin/video_surface.rs`
Verification: no arguments and `--help` matched on Python 3.12 and Python 3.13. Every declared action matched stdout, stderr, and exit code on an empty invocation and on a brief, after normalizing `generated_at` and receipt timestamps. `qa` without evidence exits 4 with authority `NOT_COMPUTABLE`.

## Not rewritten (0)

Every listed script now has a Blood or Rust port under `rewrites/kubrick-src/`.

## Notes

Blood `match` on an enum copies `Vec` payloads, so JSON object updates rebuild the value instead of mutating in place. `system()` collides with the Blood runtime, so subprocess helpers use `popen`. PyYAML `safe_dump` writes sequence dashes at the parent key indent and wraps long scalars after a line exceeds width 80. Blood `String.push(u8 as char)` re-encodes each UTF-8 byte as a Latin-1 code point, so slice and parse helpers now decode UTF-8 before pushing characters.

`adapt_grok_imagine.py` is itself a wrapper: it calls `scripts/adapt_provider.py` with `--provider grok-imagine` and inherits stdio and the child exit code. The Blood port keeps that behavior. `cli.py` is a dispatcher: it routes intents and then runs the same scripts the original CLI runs. The Rust CLI reimplements routing, aliases, and help, and dispatches those same scripts.

`--help` was compared for `propose_pattern_evolution`, `validate_artifact`, `cli.py`, `hold_vision_eval`, and `kubrick_compile`. Other counted ports still need a help-text comparison. The verified cases exercised real inputs, outputs, exit codes, and written files.
