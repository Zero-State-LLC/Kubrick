# Kubrick scripts rewrite report

Date: 2026-12-25. Scope: the 117 Python files in the rewrite list. Python
originals were left unchanged. Callers, workflows, and entry points were not
switched. `humor_rsi.py`, `llm_client.py`, `visual_rsi.py`, and
`jchain_runner.py` were not edited. Nothing was deleted, posted, spent, or
merged.

The earlier inventory already had 13 Blood rewrites and 9 Rust rewrites.
None of those paths are in this list, so none were redone.

Blood ports live under `rewrites/kubrick-scripts/blood/ports/`. Rust ports
live under `rewrites/kubrick-scripts/rust/ports/` and share `rust/common.rs`.
Blood ports call `/tmp/kubrick-rewrite-bin/utf8ops` for UTF-8 byte slices.

Verification compared each finished port with its Python original on copied
inputs. Checks covered stdout, stderr where the original writes it, exit
code, and written files. Compiling, or matching only no-args and `--help`,
was not treated as done. Library modules were verified with a harness that
calls the same functions.

## Counts

- Rewritten in Blood: 9
- Rewritten in Rust: 74
- Not rewritten: 34

## Blood (9)

### `scripts/check_workflows.py` -> `blood/ports/check_workflows.blood`

Verified: live tree PASS; copied `--root` trees for a clean workflow dir,
missing `.github/workflows`, `deploy-worker.yml`, `name: pin release`, and a
Noema body comment. stdout, stderr, and exit code matched.

### `scripts/check_doc_links.py` -> `blood/ports/check_doc_links.blood`

Verified: live tree PASS; copied tree with missing `missing.md` and
`no.jpg`. stdout and exit code matched.

### `scripts/check_deps.py` -> `blood/ports/check_deps.blood`

Verified: live tree DEGRADED report, exit 3. stdout, stderr, and exit code
matched.

Dependency: this port still shells out to `python3 -c "import yaml"` and
`python3 -c "import jsonschema"` to observe whether those Python modules
import. That is the original script's job. The port is not a wrapper around
`scripts/check_deps.py` itself.

### `scripts/audit_anti_slop.py` -> `blood/ports/audit_anti_slop.blood`

Verified: `--json` and plain text on the Hermes eval phrases for gates N, O,
P, Q, R, S, U, W, a clean sentence, a Gate W sentence, and `--input` on a
copied file. stdout and exit code matched.

### `scripts/validate_pattern_corpus.py` -> `blood/ports/validate_pattern_corpus.blood`

Verified: live tree PASS with 53 patterns; copied `--root` tree with an
incomplete sidecar. stdout and exit code matched.

### `scripts/list_receipts.py` -> `blood/ports/list_receipts.blood`

Verified: missing `--root` gives NOT_COMPUTABLE and exit 4; copied receipts
dir with one JSON receipt. stdout and exit code matched.

### `scripts/check_no_new_em_dash.py` -> `blood/ports/check_no_new_em_dash.blood`

Verified: live `--base origin/main` and `--all` PASS; copied git repo, and a
copied repo whose tracked `note.md` contains U+2014. stdout, stderr, and
exit code matched.

### `scripts/audit_release_version.py` -> `blood/ports/audit_release_version.blood`

Verified: live tree READY report; `--output` plus `--strict` wrote the same
JSON file bytes. stdout and exit code matched.

### `scripts/validate_manifest.py` -> `blood/ports/validate_manifest.blood`

Verified: live tree PASS; copied tree with `VERSION` set to `9.9.9`. stdout,
exit code, and `--output` file bytes matched.

## Rust (41)

Rust was used for these files because the verified ports need JSON object
order, PyYAML `safe_dump` bytes, or SHA-256 receipt ids. Blood 0.1.0 can
read files and print text, but the YAML dump and hash path was finished in
Rust.

### `scripts/value_coerce.py` -> `rust/ports/value_coerce.rs`

Library module. Harness called `as_float`, `as_number`, `is_blank`,
`as_text`, `text_items`, `unique_casefolded`, and `as_list` with copied JSON
values, including bool, bad string, and blank tokens. Results matched the
Python functions. No-args stdout, stderr, and exit code matched.

### `scripts/layer_leakage.py` -> `rust/ports/layer_leakage.rs`

Library module. Harness called `leakage_findings` on three copied layer
maps, including a repeated multi-word phrase and a single-word noun.
Findings matched. No-args behavior matched.

### `scripts/diagnostics.py` -> `rust/ports/diagnostics.rs`

Library module. Harness emitted a diagnostic with `KUBRICK_DIAGNOSTICS=json`
and without it, including abort exit 4. stderr and exit code matched
`diagnostic()` / `abort()`. No-args behavior matched.

### `scripts/audit_symbolic_structure.py` -> `rust/ports/audit_symbolic_structure.rs`

Verified: copied valid YAML packet PASS; copied packet with empty
`causal_actions` FAIL; `--output` file bytes matched. stdout and exit code
matched.

### `scripts/build_visual_correction_packet.py` -> `rust/ports/build_visual_correction_packet.rs`

Verified: copied fidelity report and adapter packet. stdout, written YAML,
and exit code matched, including PyYAML list indent and 80-column wrap.

### `scripts/normalize_visual_observation.py` -> `rust/ports/normalize_visual_observation.rs`

Verified: copied observer JSON. stdout, written YAML, observation id, and
exit code matched.

### `scripts/translate_motif_graph.py` -> `rust/ports/translate_motif_graph.rs`

Verified: copied VALID graph with a labeled convergence site. Also a copied
two-node graph whose site has no `observable_effect`. Python prints
`None: dented brass lantern / closed shutter`; the port matches that
rendering. stdout YAML and exit code matched, including wrapped
`audience_prompt`.

### `scripts/compare_visual_observation.py` -> `rust/ports/compare_visual_observation.rs`

Verified: copied matching expected/observation PASS; copied graph-id
mismatch NOT_COMPUTABLE. stdout, `--output` JSON, and exit code matched.

### `scripts/govern_correction_iteration.py` -> `rust/ports/govern_correction_iteration.rs`

Verified: copied PASS fidelity report, iteration 1. stdout, written YAML,
iteration id, and exit code matched.

### `scripts/record_pattern_outcome.py` -> `rust/ports/record_pattern_outcome.rs`

Verified: copied compile receipt and retrieval receipt. stdout, written
YAML, receipt id, and exit code matched.

### `scripts/structured_io.py` -> `rust/ports/structured_io.rs`

Library module. Harness loaded a copied YAML mapping. Parsed object matched
`load_mapping`. No-args behavior matched.

### `scripts/prompt_text.py` -> `rust/ports/prompt_text.rs`

Library module. Harness called `field_label` for `node_states`,
`motif_ownership`, `geometry`, and `light_states`. Labels matched. No-args
behavior matched.

### `scripts/brief_constraints.py` -> `rust/ports/brief_constraints.rs`

Library module. Harness called `collect_character_locks` and
`aspect_ratio_from` on three copied mappings. Results matched. No-args
behavior matched.

### `scripts/build_grok_review_bundle.py` -> `rust/ports/build_grok_review_bundle.rs`

Verified: copied VALID grok packet and expected state with two frames.
stdout, copied packet files, observation templates, workflow manifest, and
exit code matched.

### `scripts/compare_frame_state.py` -> `rust/ports/compare_frame_state.rs`

Verified: copied two-frame storyboard VALID; copied residue loss INVALID;
copied missing frame_id NOT_COMPUTABLE. stdout, `--output` JSON, and exit
code matched.

### `scripts/runtime_identity.py` -> `rust/ports/runtime_identity.rs`

Library module. Harness called `artifact_digest`, `revision_digest`,
`value_digest`, `revision_from_text`, and `corpus_identity` on the live
skill root. Digests matched. No-args behavior matched.

### `scripts/build_motif_graph.py` -> `rust/ports/build_motif_graph.rs`

Verified: copied two-node lantern spec. Also the copied `sample-graph` YAML
whose `node_ids: [lantern, shutter]` and `edge_ids: [0]` are flow lists.
Python exits 0 and writes block lists with `status: VALID`. The port
loads those flow lists as lists and matches stdout, written YAML, and exit
code. `--help` prints the argparse usage and options on stdout and exits 0.
A missing `--input` file exits 1 with nothing on stdout. The port formats
the traceback from the local interpreter, including the `runpy.run_module`
underline when that interpreter prints one, and each pathlib frame once.
Compared on Python 3.12.3 and Python 3.13.5. The port does not execute
`scripts/build_motif_graph.py`. Missing `--input` exits 2.

### `scripts/provenance.py` -> `rust/ports/provenance.rs`

Library module. Harness called `provenance_bucket` and `claim`. Results
matched. `utc_timestamp` matched the Python ISO UTC shape; the clock value
itself moves between the two calls.

### `scripts/prompt_action.py` -> `rust/ports/prompt_action.rs`

Library module. Harness called `authored_sentence` and `structured_action`
on a sentence, a mapping, and the placeholder action. Results matched.

### `scripts/take_select.py` -> `rust/ports/take_select.rs`

Library module. Harness called `parse_take_overrides` and `select_take`,
including a selected take and an ambiguous pair. Results matched.

### `scripts/cinematic_project_state.py` -> `rust/ports/cinematic_project_state.rs`

Library module. Harness called `build_cinematic_project_state` and
`validate_cinematic_project_state`. Fields other than `generated_at`
matched. `generated_at` is a live UTC timestamp on both sides.

### `scripts/check_hub_sync.py` -> `rust/ports/check_hub_sync.rs`

Verified: live tree PASS and `--json` PASS. stdout, stderr, and exit code
matched. The port regenerates the hub with `scripts/sync_hub_skill.sh`,
which is the original checker's own generator step.

### `scripts/compile_brief.py` -> `rust/ports/compile_brief.rs`

Library module. Harness called `complete_surface`, `fallback_forms`,
`default_relations`, `graph_spec`, and `build_structured_packet` on a
copied brief. Results matched, including the graph id hash. No-args
behavior matched.

### `scripts/runtime_deps.py` -> `rust/ports/runtime_deps.rs`

Library module. Harness called `package_name`, `dependency_missing`,
`missing_modules`, `action_requirements`, `yaml_load` on a flow-list
document, `yaml_dump`, and `require_module("jsonschema")`. Results, the
missing-jsonschema message, and exit 4 matched. `missing_modules` still
asks Python whether a module can be imported, because that is the original
observation. No-args behavior matched.

### `scripts/start_frame_gate.py` -> `rust/ports/start_frame_gate.rs`

Library module. Harness called `start_warnings` for keyframe and a silent
provider, and `stamp_asset`. Warnings, the ffmpeg handoff string, and the
stamped shot matched. No-args behavior matched.

### `scripts/sequence_adapt.py` -> `rust/ports/sequence_adapt.rs`

Library module. Harness called `sequence_shot_name` and combined two copied
shot packets, including a repeated frame id and the longest duration.
Results matched. No-args behavior matched.

### `scripts/artifact_paths.py` -> `rust/ports/artifact_paths.rs`

Library module. Harness called `kubrick_out_dir` and `write_json_artifact`
under a copied `KUBRICK_PROJECT_DIR`. Created paths and written bytes
matched. A bad artifact name exits 4 with the original message. No-args
behavior matched.

### `scripts/manifest_contract.py` -> `rust/ports/manifest_contract.rs`

Library module. Harness called `validate_manifest` on the live manifest and
on a copy whose name is not `kubrick`. Error lists matched. A missing file
and invalid JSON matched the `ManifestError` text. Invalid JSON error text
comes from CPython `json.loads`, which is the decoder the original uses.
No-args behavior matched.

### `scripts/spend_safety.py` -> `rust/ports/spend_safety.rs`

Library module. Harness called `whole_seconds`, `quote_unavailable`,
`classify_submit`, `apply_unavailable_quotes`, and `reconcile_late_bill`.
Results matched, including the billed-rate table for 4 seconds. No-args
behavior matched.

### `scripts/capability_caps.py` -> `rust/ports/capability_caps.rs`

Library module. Harness called `model_limits`, `reference_cap_error`, and
`native_audio_warnings`. With jsonschema absent, `model_limits` matched
Python: `{"model": null}` or the document model. The cap error and the
native-audio warning matched. No-args behavior matched.

### `scripts/planning_fields.py` -> `rust/ports/planning_fields.rs`

Library module. Harness called `planning_frame_fields`, `carried_camera`,
`prep_fields`, `planning_root_fields`, `document_from_packet`, and
`document_from_sources`. Results matched, including a camera object that
drops an unknown key. No-args behavior matched.

### `scripts/audit_corpus_coverage.py` -> `rust/ports/audit_corpus_coverage.rs`

Verified: live tree PASS with 53 sidecars; copied tree with one broken
sidecar FAIL. stdout, `--output` JSON, `--help`, no-args, and exit code
matched.

### `scripts/caller_paths.py` -> `rust/ports/caller_paths.rs`

Library module. Harness called `rewrite` on relative `--input`, inline
`--brief` prose, a `--` terminator, project containment, and a project
read that escapes the project root. Results and the escape error matched.
No-args and `--help` match the Python script: both print nothing and exit 0.

### `scripts/io_safety.py` -> `rust/ports/io_safety.rs`

Library module. Harness called `resolve_bounded_path`, `load_structured`,
`write_structured`, and `validate_mcp_tool_args`. Compared project reads
and writes, a write that escapes the project root, a write into
`references/`, JSON and YAML writes, MCP allow and `--help` refusal, a
missing file, and loads of 121 example, reference, and schema files.
Results and written bytes matched. No-args behavior matched.

### `scripts/production_artifacts.py` -> `rust/ports/production_artifacts.rs`

Library module. Harness called `write_artifact_tree` for a design build
with markdown, a video shot, and an image QA result. Directory layout and
written JSON and markdown bytes matched. No-args and `--help` match the
Python script: both print nothing and exit 0.

### `scripts/version_surfaces.py` -> `rust/ports/version_surfaces.rs`

Library module. Harness called `build_report` on the live tree (`READY`)
and a copied tree whose `VERSION` was changed (`NOT_READY`, 10 mismatches).
Results matched. No-args and `--help` match the Python script: both print
nothing and exit 0.

### `scripts/propagate_graph_state.py` -> `rust/ports/propagate_graph_state.rs`

Verified: copied two-frame graph and plan, written YAML, `--help`, missing
required args, invalid source graph, prohibited reset, unknown frame and
camera fields, unknown grammar terms, and lens warnings. A missing graph
or plan exits 1 with a traceback formatted by the port from the local
interpreter's caret style. That path does not execute
`scripts/propagate_graph_state.py`. With jsonschema absent, a
camera frame exits 4 with the dependency message. stdout, stderr, exit
code, and written files matched.

### `scripts/check_lint_ratchet.py` -> `rust/ports/check_lint_ratchet.rs`

Verified: live PASS with 43 tracked files, `--help`, missing baseline on a
copied tree, `--update` rewritten baseline bytes, and a copied baseline
lowered so the ratchet fails. The port runs `python3 -m ruff` and
`python3 -m mypy`, the same modules the original runs. stdout, stderr,
exit code, and written baseline matched.

### `scripts/generate_design_spec.py` -> `rust/ports/generate_design_spec.rs`

Verified: copied `templates/design-specification.yaml` and the same
document as JSON. stdout, written markdown, `--help`, and missing required
args matched. A missing input and a missing `pillars` field exit 1 with
tracebacks formatted by the port. Those paths do not execute
`scripts/generate_design_spec.py`. The missing-input traceback follows the
local interpreter, including whether `runpy.run_module` and `main()` are
underlined.

### `scripts/provider_limits.py` -> `rust/ports/provider_limits.rs`

Library module. Harness called `model_limits`, `duration_refusal`,
`reference_aspect_refusal`, `packet_reference_refusals`, `image_packet`,
`billed_credits`, and `short_beat_threshold`. Compared in-range and
out-of-range durations, reference aspects, a packet refusal, a board
packet with and without aspect, and billed credits. With jsonschema
available, `json.dumps` of those results matches the port, including
`\u2013` for the en dash in refusal messages. With jsonschema absent,
`model_limits`, `duration_refusal`, `reference_aspect_refusal`, and
`billed_credits` raise `ModuleNotFoundError`; the port exits 1 with the
same provider frames. `image_packet({})` still matches without jsonschema.
No-args and `--help` match the Python script: both print nothing and exit 0.

### `scripts/edit_route.py` -> `rust/ports/edit_route.rs`

Library module. Harness called `route`, `trigger_kinds`, `validate_drafts`,
and `apply_drafts`. Compared hold review, material mask, unknown label,
bad mask provider, nail instruction, ambiguous draft, schema failures,
approval refusal, and a written patch. Results and written bytes matched.
With jsonschema absent, `validate_drafts` exits 4 with the dependency
message. No-args and `--help` match the Python script: both print nothing
and exit 0.

### `scripts/validate_artifact.py` -> `rust/ports/validate_artifact.rs`

Verified with jsonschema available: `--help`, missing required args, a
copied design-specification template against its schema, an incomplete
copy that exits 1, every template and example file against every schema
in `schemas/` (455 pairs), a written `--output` file, a missing artifact,
a missing schema, and `examples/myslef-minder/takes.yaml`, which is a list
and raises `ValueError`. Missing-file and non-mapping tracebacks are
formatted by the port and do not execute `scripts/validate_artifact.py`.
With jsonschema absent, `--help` prints the install message and exits 1.
stdout, stderr, exit code, and written files matched.

### `scripts/framing.py` -> `rust/ports/framing.rs`

Library module. Harness called `motion_line`, `board_prompt`,
`needs_end_anchor`, `end_anchor`, `safe_box`, and `framing_warnings`.
Compared a start-frame shot, a 720 by 1280 safe box, chain and axis
warnings, a tight crop on a wide plate, and a proportion string that
Python `repr` quotes with double quotes. Results matched. No-args and
`--help` match the Python script: both print nothing and exit 0.

### `scripts/hold_scope.py` -> `rust/ports/hold_scope.rs`

Library module. Harness called `frame_place`, `holds_for_prompt`,
`scoped_lock_lines`, `prompt_hold_texts`, `annotate_hold`, `view_clauses`,
`sample_marginal`, `choose_sample`, `per_hold_verdict`, `plan_scope`, and
a POV appearance skip. A blank location with a location-scoped hold
returned the `LOCATION_UNSPECIFIED` string. Results matched. No-args and
`--help` match the Python script: both print nothing and exit 0.

### `scripts/validate_hermes_skill.py` -> `rust/ports/validate_hermes_skill.rs`

Verified: live PASS, `--help` (the original has no parser, so `--help` runs
the same validation), and a copied tree with a changed description and a
script that does not parse. The syntax check calls CPython `ast.parse`, the
same parser the original uses, so the SyntaxError text matches. stdout,
stderr, and exit code matched.

### `scripts/check_repeatability.py` -> `rust/ports/check_repeatability.rs`

Verified: `--help`, `-h`, `--bogus`, `--output` with no value, the live
PASS report, and a written `--output` file. With jsonschema absent, no-args
writes the compile jsonschema message to stderr and exits 1, matching
Python. `--bogus` still exits 2 from argparse before compile. The original
compiles the authority-transfer example twice through `scripts/kubrick.py`.
The port runs that same command, then hashes the stable loaded artifacts
in Rust. stdout, stderr, exit code, and the written report matched.

The shared YAML loader now folds plain and quoted continuation lines and
resolves `&anchor` / `*alias`. After that change, structured loads of the
example, reference, schema, template, and compiled artifact files matched
Python.

### `scripts/telemetry.py` -> `rust/ports/telemetry.rs`

Verified on isolated `XDG_STATE_HOME` copies, including a PATH with no
`sqlite3` command: `--help`, `-h`, no-args, missing `--action` value, an
invalid action, status, enable without a scope, enable usage, status after
enable, preview, flush with no endpoint, enable quality feedback, feedback
queued, disable, and a rejected pattern id. The port links `libsqlite3`
and does not call the `sqlite3` command. Help and argparse errors are
formatted by the local interpreter's argparse. Preview event ids differ
because each run creates its own UUID; the other event fields matched.
stdout, stderr, and exit code matched. The written database is a SQLite
file with the same consent rows.

### `scripts/ref_pack.py` -> `rust/ports/ref_pack.rs`

Library module. Harness called `pack_hashes`, `shot_mode`, `resolve_shot`,
`resolve`, `shared_pack`, and `pack_warnings`. Compared the copied
myslef-minder plan, a pack with a layout ref and a start frame, a new-angle
size change, matching and split pack hashes, an empty movie list, and an
incomplete pack. Results matched. No-args and `--help` match the Python
script: both print nothing and exit 0.

### `scripts/audio_screen_locks.py` -> `rust/ports/audio_screen_locks.rs`

Library module. Harness called `guide_sound`, `asymmetry_lines`, and `lint`.
Compared an external audio guide, a constructed plan with a long line, a
screen-side flip, `speaks: false`, a `never_clone_of` match, mirrored
references, and the copied myslef-minder plan. Results matched. No-args,
`--help`, and `--bogus` match the Python script: both print nothing and
exit 0.

### `scripts/continuity_locks.py` -> `rust/ports/continuity_locks.rs`

Library module. Harness called `normalized_lock`, `resolve_state`,
`introduced_residue`, `wardrobe_lines`, `prop_assignments`, `is_plain_top`,
`drift_warnings`, `reference_warnings`, `reference_block`,
`render_with_locks`, and `strict_enabled`. Compared the copied
myslef-minder plan, constructed wardrobe and prop plans, a transition
refusal, plain-top drift, and a reference contradiction. Results matched.
No-args, `--help`, and `--bogus` match the Python script: both print
nothing and exit 0.

### `scripts/reference_lint.py` -> `rust/ports/reference_lint.rs`

Library module. Harness called `screen_mode`, `wardrobe_lines_for`,
`merged_counts`, `prompt_lines`, `frame_locks`, `identity_inputs`,
`bound_positive`, `bleed_warnings`, `location_warnings`,
`extra_warnings`, `count_phrase`, `reference_attached`, and
`declares_feature`. Compared the copied myslef-minder plan and a
constructed plan with bleed, location contradictions, an empty cast, a
POV frame, a rear view, and a chained keyframe shot. Results matched.
No-args, `--help`, and `--bogus` match the Python script: both print
nothing and exit 0.

### `scripts/provider_capabilities.py` -> `rust/ports/provider_capabilities.rs`

Library module. Harness called capability lookup, model overlay merge,
pricing, stale warnings, and image and video refusals. Compared the live
capabilities file, a copied file, a lab-hold overlay, and a copied file
whose version is not a string. With jsonschema absent, lookup uses the
provider defaults and `load_model_capabilities` raises `ImportError`.
Results matched. No-args, `--help`, and `--bogus` match the Python
script: both print nothing and exit 0.

### `scripts/drift_registry.py` -> `rust/ports/drift_registry.rs`

Library module. Harness called `join_mitigations`, `load_registry`, and
`registry_warnings`. Compared the live registry, a copied registry, the
copied myslef-minder plan for keyframe and grok-imagine, a stale date, a
model override, and a constructed plan covering plain-top motion, a
missing reference, bleed, a location reference, a chained start, a short
beat, close framing, dim practicals, a startle, a chained snap, and a
flicker that drops a kept name. A copied registry whose version is not a
string raised the same schema error. With jsonschema or PyYAML absent,
loading the registry prints the install message and exits 4, including
the JSON diagnostic. Results matched. No-args, `--help`, and `--bogus`
match the Python script: both print nothing and exit 0.

### `scripts/adapt_grok_imagine.py` -> `rust/ports/adapt_grok_imagine.rs`

The Python original dispatches to `scripts/adapt_provider.py` and adds
`--provider grok-imagine`. The port does the same dispatch. Compared
`--help`, `-h`, no arguments, `--bogus`, `--packet` with no value, a
missing packet, the compiled myslef-minder model-adapter packet on
stdout, and the same packet written with `--output`. stdout, stderr,
exit code, and the written file matched.

### `scripts/plan_cues.py` -> `rust/ports/plan_cues.rs`

Library module. Harness called `extended_drift_hits`, `cleared_keep_names`,
`technique_matches`, and `keep_clear_warnings`. Compared the copied
myslef-minder plan and a constructed plan with close framing, dim
practicals, a startle, a chained snap, a twig snap that is not a camera
move, a flicker that drops a kept name, a sound peak, an off-screen
event, and angle triggers. Results matched. No-args, `--help`, and
`--bogus` match the Python script: both print nothing and exit 0.

### `scripts/prompt_lint.py` -> `rust/ports/prompt_lint.rs`

Library module. Harness called `brand_aliases`, `rewrite_surface`,
`lint_text`, `review_prompt`, `missing_board_locks`, and
`emit_board_prompt`. Compared brand rewrites, weak negation, positive
and negative conflicts, head-size holds, meta words, low-resolution
debris, sub-second timing, chained holds, missing board locks, and the
five guardrail checks. Also linted the four action lines on the copied
myslef-minder plan. Results matched. No-args, `--help`, and `--bogus`
match the Python script: both print nothing and exit 0.

### `scripts/retime_plan.py` -> `rust/ports/retime_plan.rs`

Compared `--help`, missing `--input`, `--bogus`, the copied myslef-minder
plan with and without takes, a flux refusal, a bad `--take`, an unknown
take, a missing input traceback, a written YAML file, and a constructed
plan with a chained shot, a missing duration, and a clock delta. Stdout,
stderr, exit code, and the written file matched.

### `scripts/video_prep_common.py` -> `rust/ports/video_prep_common.rs`

Library module. Harness called `closed`, `timeline`, `frame_label_matches`,
`frames_of`, and `prepare`. Compared the copied myslef-minder plan and
takes, plus an invalid edit-plan row. Results matched. No-args, `--help`,
and `--bogus` match the Python script: both print nothing and exit 0.

### `scripts/video_cut_qa.py` -> `rust/ports/video_cut_qa.rs`

Compared `--help`, missing `--input`, `--bogus`, the copied myslef-minder
plan, takes with a quoted final path, a flux refusal, an unknown take, a
missing plan, an invalid scene threshold, custom threshold and tolerance,
and a written YAML file. The proposed ffmpeg commands were not executed.
Stdout, stderr, exit code, and the written file matched.

### `scripts/run_hermes_evals.py` -> `rust/ports/run_hermes_evals.rs`

The original dispatches to other scripts. The port runs those same
`python3 scripts/...` commands. Compared no-args, `--help`, and `--bogus`.
Each run passed 22 cases and wrote `out/kubrick/eval-report.json`. After
replacing receipt filenames and compile timestamps, which change on every
run, stdout, stderr, exit code, and the written report matched. With
PyYAML absent, both print `pyyaml required` and exit 1.

### `scripts/vision_observe.py` -> `rust/ports/vision_observe.rs`

Compared `--help`, missing `--input`, `--bogus`, a missing fixture, a
missing case, a written `--out` file, and all 26 cases on the copied
`evals/fixtures/ep01/take_qc_cases.yaml` fixture, including the full
case list. Stdout, stderr, exit code, and the written file matched.

### `scripts/take_qc.py` -> `rust/ports/take_qc.rs`

Library module. Harness called `score_full` and `ffmpeg_opted_in`.
Compared all 26 copied take-QC cases, constructed VLM, identity,
timestamp, and ffmpeg opt-in inputs, and fixture runners that return
pass, fail, or a contradictory result. Results matched. No-args,
`--help`, and `--bogus` match the Python script: both print nothing
and exit 0.

### `scripts/take_ledger.py` -> `rust/ports/take_ledger.rs`

Compared `--help`, missing arguments, `--bogus`, the copied myslef-minder
storyboard and takes for retakes 04, 06, and 03, an unknown retake, a
missing storyboard, a bad `--take`, a missing file traceback, and a
written YAML file. Harness calls `impact` and `reconcile_late_bill`
matched. Stdout, stderr, exit code, and the written file matched.

### `scripts/closed_loop_visual_qa.py` -> `rust/ports/closed_loop_visual_qa.rs`

The original dispatches to `normalize_visual_observation.py`,
`compare_visual_observation.py`, `build_visual_correction_packet.py`, and
`govern_correction_iteration.py`. The port runs those same
`python3 scripts/...` commands. Compared `--help`, missing arguments,
`--bogus`, a bad `--confidence`, a bad `--iteration`, a bad `--method`, a
matching observation, a revise observation, a graph-id mismatch, a missing
observation traceback, a missing expected file, a JSON expected file,
`--confidence 0.5` with `--method generic-json`, and a previous fidelity
report with `--iteration 2`. Stdout, stderr, exit code, and the written
observation, fidelity report, correction packet, governance receipt, and
loop receipt matched. With PyYAML absent, both print `pyyaml required` and
exit 1. The port asks `python3 -c "import yaml"` whether PyYAML imports,
then prints that same refusal.

### `scripts/spend_plan.py` -> `rust/ports/spend_plan.rs`

Library module. Harness called `spend_estimate`, `budget_error`,
`shot_count_warning`, `multi_shot_prompt`, `keyframe_extras`,
`stamp_closed`, `whole_number`, and `attach_spend`. Compared the copied
myslef-minder plan, a generic provider with no price, missing and shared
clip seconds, budget caps, a constructed plan with character locks, and
stamp cases. Results matched. With jsonschema absent, the keyframe
estimate is `NOT_COMPUTABLE` and the shot-count warning still matches.
No-args, `--help`, and `--bogus` print nothing and exit 0.

The port calls the verified Rust ports of `provider_capabilities`,
`provider_limits`, `continuity_locks`, and `reference_lint` for pricing,
billed credits, prop assignments, and prompt lines. It does not execute
`scripts/spend_plan.py`.

### `scripts/film_grammar.py` -> `rust/ports/film_grammar.rs`

Library module. Harness called `load_grammar`, `frame_prep_warnings`,
`storyboard_warning_lines`, `direction_clauses`, and `shot_camera`.
Compared the live grammar file, the copied myslef-minder frames, and
constructed camera, cut, lens, negated-move, unknown-field, and chain
cases. Results matched. A grammar file with too few entries raises the
same schema message. A missing file reports the same path error. With
PyYAML or jsonschema absent, both exit 4 with the install message.
No-args, `--help`, and `--bogus` print nothing and exit 0.

### `scripts/board_qc.py` -> `rust/ports/board_qc.rs`

Compared `--help`, missing `--input`, `--bogus`, a missing input, a
list-valued input, a missing case, a written `--out` file, and all 19
cases on the copied `evals/fixtures/ep01/board_gate_cases.yaml` fixture.
Stdout, stderr, exit code, and the written file matched. Harness calls
`carrier_for`, `prep_effects`, and `blocks_video_packet` matched on
reference, identity, start-frame, contradicted-hand, and receipt cases,
including a receipt that stops matching after the character locks change.

### `scripts/shot_plan.py` -> `rust/ports/shot_plan.rs`

Library module. Harness called `duration_warnings`, `short_beat_warnings`,
`validate_joins`, `generation_seconds`, `padding_errors`,
`match_techniques`, `collect_prep`, `enrich_prompts`, `shot_directives`,
`cut_list`, `dropped_references`, `exclusivity_reason`,
`prompted_parameters`, `opens_with_exit`, `frame_references`,
`with_generated_duration`, `attach_plan`, `dedupe_warnings`,
`warnings_in`, and `merged_warnings`. Compared copied
`examples/myslef-minder/storyboard-plan.yaml`,
`examples/authority-transfer-storyboard/storyboard-plan.yaml`, and
`examples/signal-lantern/storyboard-plan.yaml`, plus constructed join,
exit, nested-duration, opted-technique, and extra-lock cases for
keyframe, grok-imagine, runway, and luma. Results matched. With
jsonschema absent, both exit 4 with the install message. No-args,
`--help`, and `-h` print nothing and exit 0.

The port calls the verified Rust ports of `provider_capabilities`,
`provider_limits`, `plan_cues`, `continuity_locks`, `reference_lint`,
`audio_screen_locks`, `board_qc`, `drift_registry`, `film_grammar`,
`framing`, `ref_pack`, `spend_plan`, and `planning_fields`. It does not
execute `scripts/shot_plan.py`.

### `scripts/storyboard_prompts.py` -> `rust/ports/storyboard_prompts.rs`

Library module. Harness called `parse_document`, `is_storyboard`,
`labels_from_document`, `shots_from_document`, `shots_from_text`, and
`adapter_packet_from_document`. Compared copied
`examples/myslef-minder/storyboard-plan.yaml`,
`examples/authority-transfer-storyboard/storyboard-plan.yaml`, and
`examples/signal-lantern/storyboard-plan.yaml`, plus a constructed
two-frame document, a non-storyboard string, empty text, valid JSON, and
invalid JSON. Results matched. No-args, `--help`, and `-h` print nothing
and exit 0.

The port calls the verified Rust ports of `film_grammar`, `prompt_action`,
`prompt_lint`, `shot_plan`, `brief_constraints`, and `planning_fields`.
It does not execute `scripts/storyboard_prompts.py`.

### `scripts/lock_carriers.py` -> `rust/ports/lock_carriers.rs`

Library module. Harness called `lock_table`, `compiled_prompt_text`,
`carrier_for`, `negative_only_warnings`, `positive_omitted`, and
`_recommendation`. Compared the same three copied storyboard plans, a
constructed critical light lock whose positive line is absent from the
prompt, and a start frame with human hands on a silicon lock. Results
matched. No-args, `--help`, and `-h` print nothing and exit 0.

The port calls the verified Rust ports of `storyboard_prompts`,
`continuity_locks`, `reference_lint`, `hold_scope`,
`provider_capabilities`, and `board_qc`. `board_qc` gained a harness call
that reports whether a board receipt still matches. The `board_qc` CLI
`--help` output is unchanged. The port does not execute
`scripts/lock_carriers.py`.

### `scripts/jev_holds.py` -> `rust/ports/jev_holds.rs`

Library module. Harness called `hold_list`, `compiled_prompts`,
`select_prompts`, and `prompts_for_cues`. Compared the same three copied
storyboard plans on image, video, and keyframe channels, a missing shot
label, empty documents, and an invalid `hold_list`. Results matched.
`compiled_prompts` now calls the Rust `storyboard_prompts` port. No-args,
`--help`, and `-h` print nothing and exit 0.

### `scripts/retrieve_symbolic_patterns.py` -> `rust/ports/retrieve_symbolic_patterns.rs`

Compared `--help`, `--bogus`, `--brief` with no value, a missing brief
traceback, `--no-cache`, `--gap-report-only`, and a cache hit on copied
`examples/signal-lantern/brief.yaml`, `examples/myslef-minder/brief.yaml`,
`examples/authority-transfer-storyboard/brief.yaml`, and
`examples/signal-lantern/ambiguous-brief.yaml`. Stdout, stderr, exit code,
and the written cache and receipt files matched after replacing the
timestamp and the receipt filename stamp, which change on every run. With
PyYAML absent, both print `pyyaml required. pip install pyyaml` and exit 1.

The port calls the verified Rust ports of `artifact_paths` and
`provenance`. It asks `python3 -c "import yaml"` whether PyYAML imports,
the same dependency the original requires. It does not execute
`scripts/retrieve_symbolic_patterns.py`. The shared YAML printer now
quotes `N:M` scalars such as `9:16`, matching PyYAML. The copied
myslef-minder retime output still matched after that printer change.

### `scripts/retrieve_symbolic_patterns_registry.py` -> `rust/ports/retrieve_symbolic_patterns_registry.rs`

Compared `--help`, `--bogus`, `--brief` with no value, `--fit-verdicts`
with no value, a missing brief traceback, a missing fit-verdict traceback,
`--no-cache`, `--gap-report-only`, `--show-routes`, a cache hit, and
`--fit-verdicts` on the copied retrieval fixtures. Briefs were
`examples/signal-lantern/brief.yaml`, `examples/myslef-minder/brief.yaml`,
and `examples/authority-transfer-storyboard/brief.yaml`. Stdout, stderr,
exit code, and the written cache and receipt files matched after replacing
the timestamp and the receipt filename stamp. With PyYAML absent, both
print `pyyaml required. pip install pyyaml` and exit 1.

The port calls the verified Rust ports of `retrieve_symbolic_patterns`,
`artifact_paths`, and `provenance`. It asks `python3 -c "import yaml"`
whether PyYAML imports. It does not execute
`scripts/retrieve_symbolic_patterns_registry.py`.

### `scripts/build_model_adapter_packet.py` -> `rust/ports/build_model_adapter_packet.rs`

Compared `--help`, no arguments, `--bogus`, `--graph` with no value, a
missing graph traceback, an invalid graph, a JSON graph, and `--output`
files. Graphs and storyboards were copied from compiles of
`examples/signal-lantern/brief.yaml`, `examples/myslef-minder/brief.yaml`,
and `examples/authority-transfer-storyboard/brief.yaml`, with providers
`generic`, `keyframe`, `flux`, and `grok-imagine`. Stdout, stderr, exit
code, and written packet files matched. With PyYAML absent, both print
`pyyaml required` and exit 1.

The port calls the verified Rust ports of `planning_fields`, `shot_plan`,
`film_grammar`, `prompt_action`, `brief_constraints`, and `io_safety`.
It asks `python3 -c "import yaml"` whether PyYAML imports. It does not
execute `scripts/build_model_adapter_packet.py`. The shared YAML loader
now keeps a graph id such as `675e886667438410` as a string and decodes
double-quoted escapes such as `\u2014`. The shared YAML printer quotes
ISO dates and leading-zero digit strings, and it double-quotes non-ASCII
scalars. `shot_plan` now passes nested maps to sibling ports without
sorting their keys. The copied signal-lantern retrieval gap report and
the myslef-minder retime invocation still matched after those shared
changes.

## Not rewritten (34)

These files do not yet have a verified Blood or Rust port. Work on them
continues on this branch.

- `scripts/adapt_keyframe.py`: verified port not completed
- `scripts/adapt_provider.py`: verified port not completed
- `scripts/board_image_gate.py`: verified port not completed
- `scripts/board_pixels.py`: verified port not completed
- `scripts/board_vision.py`: verified port not completed
- `scripts/design_surface.py`: verified port not completed
- `scripts/extract_forge_signals.py`: verified port not completed
- `scripts/graph_operators.py`: verified port not completed
- `scripts/hold_vision.py`: verified port not completed
- `scripts/image_surface.py`: verified port not completed
- `scripts/intent_router.py`: verified port not completed
- `scripts/jev_client.py`: verified port not completed
- `scripts/jev_gate.py`: verified port not completed
- `scripts/kubrick.py`: verified port not completed
- `scripts/kubrick_compile.py`: verified port not completed
- `scripts/kubrick_wizard.py`: verified port not completed
- `scripts/mcp_kubrick_server.py`: verified port not completed
- `scripts/production_engine.py`: verified port not completed
- `scripts/production_surface.py`: verified port not completed
- `scripts/propose_pattern_evolution.py`: verified port not completed
- `scripts/script_surface.py`: verified port not completed
- `scripts/surface_common.py`: verified port not completed
- `scripts/surface_compilers.py`: verified port not completed
- `scripts/surface_design.py`: verified port not completed
- `scripts/surface_design_extra.py`: verified port not completed
- `scripts/surface_image.py`: verified port not completed
- `scripts/surface_script.py`: verified port not completed
- `scripts/surface_script_extra.py`: verified port not completed
- `scripts/surface_video.py`: verified port not completed
- `scripts/symbolic_ledger.py`: verified port not completed
- `scripts/video_cues.py`: verified port not completed
- `scripts/video_packet_bridge.py`: verified port not completed
- `scripts/video_runbook.py`: verified port not completed
- `scripts/video_surface.py`: verified port not completed

## Build

```
bash rewrites/kubrick-scripts/build_utf8ops.sh
bash rewrites/kubrick-scripts/build_blood.sh check_workflows
bash rewrites/kubrick-scripts/build_rust.sh value_coerce
```
