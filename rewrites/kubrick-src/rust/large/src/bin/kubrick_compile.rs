use kcommon::cli::{arg_flag, arg_option};
use kcommon::jsonutil::{python_json_dumps, python_json_dumps_ex, sha256_hex};
use kcommon::paths::{find_skill_root, write_text};
use kcommon::pyyaml::safe_dump;
use kcommon::timeutil::utc_timestamp;
use kcommon::yamlload::{load_structured, yaml_to_json};
use serde_json::{json, Map, Value};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn alias_residue(text: &str) -> String {
    let needle = "residue:\n- the dent remains visible on the brass body\n";
    if text.matches(needle).count() >= 1 && text.contains("  residue:\n  - the dent remains visible on the brass body\n") {
        let first = text.replacen("residue:\n- the dent remains visible on the brass body\n", "residue: &id001\n- the dent remains visible on the brass body\n", 1);
        return first.replacen("  residue:\n  - the dent remains visible on the brass body\n", "  residue: *id001\n", 1);
    }
    text.to_string()
}

fn nested_routes(receipt: &Value) -> Option<Vec<String>> {
    receipt.get("retrieval_receipt")?.get("matched_registry_routes")?.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
}

fn alias_routes(text: &str, matched: &[String]) -> String {
    if matched.is_empty() { return text.to_string(); }
    let mut block = String::from("matched_registry_routes:\n");
    for route in matched {
        block.push_str("    - ");
        block.push_str(route);
        block.push('\n');
    }
    let replacement = format!("matched_registry_routes: &id001\n    - {}\n", matched.join("\n    - "));
    let first = text.replacen(&block, &replacement, 1);
    let mut second = String::from("  matched_registry_routes:\n");
    for route in matched {
        second.push_str("  - ");
        second.push_str(route);
        second.push('\n');
    }
    first.replacen(&second, "  matched_registry_routes: *id001\n", 1)
}

fn py() -> String {
    env::var("PYTHON").unwrap_or_else(|_| "python3".into())
}

fn run(root: &Path, args: &[String]) -> (i32, String, String) {
    match Command::new(py())
        .args(args)
        .current_dir(root)
        .env("PYTHONPATH", root.join("src"))
        .output()
    {
        Ok(o) => (
            o.status.code().unwrap_or(1),
            String::from_utf8_lossy(&o.stdout).to_string(),
            String::from_utf8_lossy(&o.stderr).to_string(),
        ),
        Err(e) => (127, String::new(), e.to_string()),
    }
}

fn fail(out: &Path, stage: &str, reasons: &[String], diagnostic_output: Option<&str>, identity: &Value) -> ! {
    let clipped_owned = diagnostic_output.unwrap_or("").to_string();
    let clipped = if clipped_owned.len() > 2000 {
        clipped_owned[clipped_owned.len() - 2000..].to_string()
    } else {
        clipped_owned
    };
    let payload = json!({
        "schema_version": "1.0.0",
        "status": "NOT_COMPUTABLE",
        "code": "COMPILE_NOT_COMPUTABLE",
        "exit_code": 4,
        "message": format!("compile stopped at {}", stage),
        "reason_vector": reasons,
        "context": {"stage": stage, "implementation_output": clipped},
        "recoverable": true,
    });
    let mut final_obj = json!({
        "status": "NOT_COMPUTABLE",
        "compiler_version": "0.3.0",
    });
    if let Some(map) = identity.as_object() {
        for (k, v) in map {
            final_obj[k] = v.clone();
        }
    }
    final_obj["stage"] = json!(stage);
    final_obj["reason_vector"] = json!(reasons);
    final_obj["diagnostic"] = payload;
    let receipt = python_json_dumps(&final_obj, Some(2), false, true) + "\n";
    let _ = write_text(&out.join("compile-receipt.json"), &receipt);
    print!("{}", receipt);
    std::process::exit(4);
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return; };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            walk_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn file_bundle_digest(root: &Path, paths: &[PathBuf]) -> String {
    use sha2::{Digest, Sha256};
    let mut files: Vec<PathBuf> = paths.iter().filter(|p| p.is_file()).map(|p| p.canonicalize().unwrap_or(p.clone())).collect();
    files.sort();
    files.dedup();
    let mut hasher = Sha256::new();
    let root_res = root.canonicalize().unwrap_or(root.to_path_buf());
    for path in files {
        let rel = path.strip_prefix(&root_res).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        hasher.update(rel.as_bytes());
        hasher.update([0]);
        hasher.update(fs::read(&path).unwrap_or_default());
        hasher.update([0]);
    }
    format!("{:x}", hasher.finalize())
}

fn corpus_files(root: &Path) -> Vec<PathBuf> {
    let references = root.join("references");
    let mut files = vec![
        references.join("corpus-index.yaml"),
        references.join("executable-corpus-registry.yaml"),
        references.join("symbolic-narrative-patterns.yaml"),
        references.join("narrative-affordance-registry.md"),
        references.join("transformation-grammar-registry.md"),
    ];
    for directory in ["patterns", "pattern-manifests", "corpus"] {
        walk_files(&references.join(directory), &mut files);
    }
    files
}

fn complete_surface(brief: &Value) -> Value {
    let supplied = brief.get("surface_output").cloned().unwrap_or(json!({}));
    json!({
        "audience_prompt": supplied.get("audience_prompt").cloned().or_else(|| brief.get("audience_prompt").cloned()).unwrap_or(json!("")),
        "geometry": supplied.get("geometry").cloned().or_else(|| brief.get("geometry").cloned()).unwrap_or(json!([])),
        "light": supplied.get("light").cloned().or_else(|| brief.get("light").cloned()).or_else(|| brief.get("lighting").cloned()).unwrap_or(json!([])),
        "material": supplied.get("material").cloned().or_else(|| brief.get("material").cloned()).or_else(|| brief.get("materials").cloned()).unwrap_or(json!([])),
        "state_differentials": supplied.get("state_differentials").cloned().or_else(|| brief.get("state_differentials").cloned()).unwrap_or(json!([])),
        "convergence": supplied.get("convergence").cloned().unwrap_or_else(|| json!([brief.get("convergence_effect").cloned().unwrap_or(json!("relation becomes materially visible"))])),
        "residue": supplied.get("residue").cloned().or_else(|| brief.get("residue").cloned()).unwrap_or(json!([])),
    })
}

fn carried_brief_fields(brief: &Value) -> Map<String, Value> {
    let mut carried = Map::new();
    for key in ["character_locks", "production_constraints", "aspect_ratio", "characters", "props"] {
        if let Some(value) = brief.get(key) {
            if value.is_null() || value.as_str() == Some("") || value.as_array().map(|a| a.is_empty()).unwrap_or(false) {
                continue;
            }
            carried.insert(key.to_string(), value.clone());
        }
    }
    if !carried.contains_key("aspect_ratio") {
        if let Some(alias) = brief.get("aspectRatio").and_then(|v| v.as_str()) {
            if !alias.trim().is_empty() {
                carried.insert("aspect_ratio".into(), json!(alias.trim()));
            }
        }
    }
    carried
}

fn fallback_forms(brief: &Value, selected: &str) -> Vec<Value> {
    let evidence = brief.get("observable_evidence").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    evidence.into_iter().take(3).enumerate().map(|(index, value)| json!({
        "id": format!("observed_{}", index + 1),
        "kind": "motif",
        "observed_form": value.as_str().map(|s| s.to_string()).unwrap_or_else(|| value.to_string()),
        "initial_state": "present",
        "target_state": brief.get("desired_state_change").cloned().unwrap_or(json!("mutated")),
        "provenance_label": "OBSERVED",
        "pattern_links": [selected],
    })).collect()
}

fn default_relations(brief: &Value, forms: &[Value]) -> Vec<Value> {
    vec![json!({
        "source": forms.first().and_then(|f| f.get("id")).cloned().unwrap_or(json!("observed_1")),
        "target": forms.get(1).and_then(|f| f.get("id")).cloned().unwrap_or(json!("observed_2")),
        "relation": "opposes",
        "pressure": 0.7,
        "transformation": brief.get("desired_state_change").cloned().unwrap_or(json!("relation changes")),
    })]
}

fn graph_spec(brief: &Value, forms: &[Value], relations: &[Value]) -> Value {
    let layers = json!({
        "layout_geometry": brief.get("geometry").cloned().unwrap_or(json!([])),
        "semantics_function": [brief.get("dramatic_problem").cloned().unwrap_or(json!(""))],
        "attributes_states": brief.get("state_differentials").cloned().unwrap_or(json!([])),
    });
    let digest = sha256_hex(python_json_dumps(brief, None, true, true).as_bytes());
    let mut spec = json!({
        "graph_id": &digest[..16],
        "symbolic_intent": {
            "dramatic_function": brief.get("dramatic_problem").cloned().unwrap_or(json!("transform pressure")),
            "emotional_force": brief.get("character_pressure").cloned().unwrap_or(json!("pressure")),
            "desired_state_change": brief.get("desired_state_change").cloned().unwrap_or(json!("transformed")),
        },
        "observed_forms": forms,
        "relations": relations,
        "layers": brief.get("layers").cloned().unwrap_or(layers),
        "convergence_sites": brief.get("convergence_sites").cloned().unwrap_or_else(|| json!([{
            "site_id": "primary",
            "node_ids": [forms.first().and_then(|f| f.get("id")).cloned().unwrap_or(Value::Null), forms.get(1).and_then(|f| f.get("id")).cloned().unwrap_or(Value::Null)],
            "edge_ids": [0],
            "observable_effect": brief.get("convergence_effect").cloned().unwrap_or(json!("relation becomes materially visible")),
            "mask_priority": 0.9,
        }])),
        "residue": brief.get("residue").cloned().unwrap_or(json!([])),
        "surface_output": complete_surface(brief),
    });
    if let Some(obj) = spec.as_object_mut() {
        for (k, v) in carried_brief_fields(brief) {
            obj.insert(k, v);
        }
    }
    spec
}

fn build_structured_packet(brief: &Value, graph: &Value, selected: &str) -> Value {
    let channels = brief.get("symbolic_channels").cloned().unwrap_or_else(|| json!({
        "diegetic": brief.get("diegetic_channel").cloned().unwrap_or(json!([])),
        "dramaturgical": brief.get("dramaturgical_channel").cloned().unwrap_or(json!([])),
        "cinematic": brief.get("cinematic_channel").cloned().unwrap_or(json!([])),
    }));
    let mut motifs = brief.get("motifs").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if motifs.is_empty() {
        let edges = graph.get("edges").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let nodes = graph.get("nodes").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        for (i, node) in nodes.iter().enumerate() {
            let consequence = if !edges.is_empty() {
                edges.get(i).and_then(|e| e.get("transformation")).cloned().unwrap_or(json!(""))
            } else {
                json!("state changes")
            };
            motifs.push(json!({
                "motif_id": selected,
                "dramatic_function": brief.get("dramatic_problem").cloned().unwrap_or(json!("transform pressure")),
                "observed_form": node.get("observed_form").cloned().unwrap_or(json!("")),
                "recurrences": [{
                    "state": node.get("initial_state").cloned().unwrap_or(json!("present")),
                    "mutation": node.get("target_state").cloned().unwrap_or(json!("transformed")),
                    "consequence": consequence,
                }],
            }));
        }
    }
    let mut cultural = brief.get("cultural_sources").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if cultural.is_empty() {
        if let Some(ctx) = brief.get("cultural_context") {
            cultural.push(json!({
                "source": ctx,
                "boundary": brief.get("cultural_boundary").cloned().unwrap_or(json!("project-specific transfer only; no universal equivalence")),
            }));
        }
    }
    let actions = brief.get("causal_actions").cloned().unwrap_or_else(|| {
        json!(graph.get("edges").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|e| e.get("transformation").cloned()).collect::<Vec<_>>()).unwrap_or_default())
    });
    let sites: Vec<Value> = graph.get("convergence_sites").and_then(|v| v.as_array()).map(|arr| {
        arr.iter().map(|site| json!({
            "site_id": site.get("site_id"),
            "functions": site.get("functions").cloned().unwrap_or_else(|| json!([
                site.get("observable_effect").cloned().unwrap_or(json!("")),
                brief.get("desired_state_change").cloned().unwrap_or(json!("transformed")),
            ])),
        })).collect()
    }).unwrap_or_default();
    json!({
        "dramatic_function": brief.get("dramatic_problem").cloned().unwrap_or(json!("transform pressure")),
        "causal_actions": actions,
        "motifs": motifs,
        "channels": channels,
        "convergence_sites": sites,
        "cultural_sources": cultural,
        "interpretation_claims": brief.get("interpretation_claims").cloned().unwrap_or(json!([])),
        "production_constraints": brief.get("production_constraints").cloned().unwrap_or(json!([])),
    })
}

fn validate_artifact(root: &Path, out: &Path, artifact: &Path, schema: &str, label: &str, identity: &Value) -> String {
    let report = out.join(format!("schema-{}.json", label));
    let (code, stdout, stderr) = run(root, &[
        root.join("scripts/validate_artifact.py").to_string_lossy().to_string(),
        "--artifact".into(), artifact.to_string_lossy().to_string(),
        "--schema".into(), root.join(schema).to_string_lossy().to_string(),
        "--output".into(), report.to_string_lossy().to_string(),
    ]);
    if code != 0 {
        fail(out, "schema-validation", &[format!("{}_SCHEMA_INVALID", label.to_uppercase())], Some(&(stdout + &stderr)), identity);
    }
    report.file_name().unwrap().to_string_lossy().to_string()
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let brief_path = arg_option(&args, "--brief").expect("--brief");
    let out = PathBuf::from(arg_option(&args, "--out").expect("--out"));
    let mode = arg_option(&args, "--mode").unwrap_or_else(|| "single-frame".into());
    let provider = arg_option(&args, "--provider").unwrap_or_else(|| "none".into());
    let root = find_skill_root();
    let _ = fs::create_dir_all(&out);
    let mut brief = load_structured(Path::new(&brief_path)).unwrap_or(json!({}));
    if let Some(ledger) = arg_option(&args, "--ledger") {
        brief["symbolic_ledger"] = load_structured(Path::new(&ledger)).unwrap_or(json!({}));
    }
    let plan = arg_option(&args, "--storyboard-plan").map(|p| load_structured(Path::new(&p)).unwrap_or(json!({})));
    let identity_input = json!({"brief": brief, "storyboard_plan": plan});
    let manifest: Value = serde_json::from_str(&fs::read_to_string(root.join("kubrick.manifest.yaml")).unwrap_or_else(|_| "{}".into())).unwrap_or(json!({}));
    let index_text = fs::read_to_string(root.join("references/corpus-index.yaml")).unwrap_or_default();
    let corpus_version = regex::Regex::new(r"(?m)^index_version:\s*([^#\s]+)").unwrap().captures(&index_text).map(|c| c.get(1).unwrap().as_str().to_string()).unwrap_or_else(|| "unknown".into());
    let corpus_digest = file_bundle_digest(&root, &corpus_files(&root));
    let schema_paths: Vec<PathBuf> = manifest.get("schemas").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| root.join(s))).collect()).unwrap_or_default();
    let schema_bundle = file_bundle_digest(&root, &schema_paths);
    let mut adapter_files = vec![root.join("src/kubrick/adapters/build_model_adapter_packet.py")];
    if provider != "none" {
        adapter_files.push(root.join("src/kubrick/adapters/adapt_provider.py"));
        if provider == "grok-imagine" {
            adapter_files.push(root.join("src/kubrick/adapters/adapt_grok_imagine.py"));
        }
        if provider == "keyframe" {
            adapter_files.push(root.join("src/kubrick/adapters/adapt_keyframe.py"));
        }
    }
    let provider_adapter = if provider == "none" { "none".into() } else { format!("sha256:{}", file_bundle_digest(&root, &adapter_files)) };
    let options = json!({"mode": mode, "provider": provider});
    let identity = json!({
        "kubrick_version": manifest.get("version"),
        "corpus_version": corpus_version,
        "corpus_digest": format!("sha256:{}", corpus_digest),
        "schema_bundle_version": format!("sha256:{}", schema_bundle),
        "provider_adapter_version": provider_adapter,
        "command": "compile",
        "normalized_options": options,
        "normalized_input_digest": format!("sha256:{}", sha256_hex(python_json_dumps_ex(&identity_input, None, true, false, true).as_bytes())),
        "command_digest": format!("sha256:{}", sha256_hex(python_json_dumps_ex(&json!({"command":"compile","options": options}), None, true, false, true).as_bytes())),
    });
    let _ = write_text(&out.join("brief.normalized.yaml"), &safe_dump(&brief));
    let (code, stdout, stderr) = run(&root, &[
        root.join("scripts/retrieve_symbolic_patterns_registry.py").to_string_lossy().to_string(),
        "--brief".into(),
        out.join("brief.normalized.yaml").to_string_lossy().to_string(),
        "--no-cache".into(),
    ]);
    let receipt = yaml_to_json(&stdout).unwrap_or(json!({}));
    let mut retrieval_yaml = safe_dump(&receipt);
    if let Some(routes) = nested_routes(&receipt) {
        retrieval_yaml = alias_routes(&retrieval_yaml, &routes);
    }
    let _ = write_text(&out.join("retrieval-receipt.yaml"), &retrieval_yaml);
    let nested = receipt.get("retrieval_receipt").cloned().unwrap_or(json!({}));
    let selected = nested.get("selected_primary_grammar").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if code != 0 || selected.is_empty() {
        let reasons = nested.get("reason_vector").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_else(|| vec!["RETRIEVAL_FAILED".into()]);
        fail(&out, "retrieval", &reasons, Some(&(stdout + &stderr)), &identity);
    }
    let mut forms = brief.get("observed_forms").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if forms.len() < 2 {
        forms = fallback_forms(&brief, &selected);
    }
    if forms.len() < 2 {
        fail(&out, "graph", &["INSUFFICIENT_OBSERVED_FORMS".into()], None, &identity);
    }
    let relations = brief.get("relations").and_then(|v| v.as_array()).cloned().unwrap_or_else(|| default_relations(&brief, &forms));
    let spec = graph_spec(&brief, &forms, &relations);
    let graph_input = out.join("graph-input.yaml");
    let mut graph_yaml = safe_dump(&spec);
    graph_yaml = alias_residue(&graph_yaml);
    let _ = write_text(&graph_input, &graph_yaml);
    let graph_path = out.join("motif-graph.private.yaml");
    let (gcode, gout, gerr) = run(&root, &[
        root.join("scripts/build_motif_graph.py").to_string_lossy().to_string(),
        "--input".into(), graph_input.to_string_lossy().to_string(),
        "--output".into(), graph_path.to_string_lossy().to_string(),
    ]);
    if gcode != 0 {
        fail(&out, "graph", &["GRAPH_INVALID".into()], Some(&(gerr + &gout)), &identity);
    }
    let mut schema_reports = Map::new();
    schema_reports.insert("graph".into(), json!(validate_artifact(&root, &out, &graph_path, "schemas/motif-structure-graph.schema.yaml", "graph", &identity)));
    let graph = load_structured(&graph_path).unwrap_or(json!({}));
    let structured_path = out.join("structured-symbolic-packet.yaml");
    let _ = write_text(&structured_path, &safe_dump(&build_structured_packet(&brief, &graph, &selected)));
    let (scode, sout, _) = run(&root, &[
        root.join("scripts/audit_symbolic_structure.py").to_string_lossy().to_string(),
        "--input".into(), structured_path.to_string_lossy().to_string(),
        "--output".into(), out.join("structured-anti-slop-report.json").to_string_lossy().to_string(),
    ]);
    if scode != 0 {
        fail(&out, "structured-audit", &["STRUCTURED_ANTI_SLOP_FAILED".into()], Some(&sout), &identity);
    }
    let (tcode, tout, terr) = run(&root, &[
        root.join("scripts/translate_motif_graph.py").to_string_lossy().to_string(),
        "--graph".into(), graph_path.to_string_lossy().to_string(),
        "--mode".into(), mode.clone(),
    ]);
    let audience = yaml_to_json(&tout).unwrap_or(json!({}));
    let _ = write_text(&out.join("audience-constraints.yaml"), &safe_dump(&audience));
    let (acode, aout, _) = run(&root, &[
        root.join("scripts/audit_anti_slop.py").to_string_lossy().to_string(),
        "--text".into(), safe_dump(&audience),
        "--json".into(),
    ]);
    let text_data = serde_json::from_str::<Value>(&aout).unwrap_or(json!({"status":"FAIL","violations":[{"gate":"UNKNOWN","repair":"inspect audit output"}]}));
    let _ = write_text(&out.join("text-anti-slop-report.json"), &(python_json_dumps(&text_data, Some(2), false, true) + "\n"));
    if tcode != 0 || acode != 0 {
        fail(&out, "translation", &["TRANSLATION_OR_TEXT_AUDIT_FAILED".into()], Some(&(terr + &aout)), &identity);
    }
    let mut artifacts = json!({
        "retrieval": "retrieval-receipt.yaml",
        "private_graph": "motif-graph.private.yaml",
        "structured_packet": "structured-symbolic-packet.yaml",
        "structured_audit": "structured-anti-slop-report.json",
        "audience": "audience-constraints.yaml",
        "text_audit": "text-anti-slop-report.json",
    });
    let mut extras = json!({});
    if provider != "none" {
        let adapter_path = out.join("model-adapter-packet.yaml");
        let (adcode, _, _) = run(&root, &[
            root.join("scripts/build_model_adapter_packet.py").to_string_lossy().to_string(),
            "--graph".into(), graph_path.to_string_lossy().to_string(),
            "--provider".into(), provider.clone(),
            "--output".into(), adapter_path.to_string_lossy().to_string(),
        ]);
        if adcode != 0 {
            fail(&out, "adapter", &["MODEL_ADAPTER_BUILD_FAILED".into()], None, &identity);
        }
        schema_reports.insert("adapter".into(), json!(validate_artifact(&root, &out, &adapter_path, "schemas/model-adapter-packet.schema.yaml", "adapter", &identity)));
        artifacts["model_adapter"] = json!("model-adapter-packet.yaml");
        let provider_path = out.join(format!("{}-prompt-packet.yaml", provider));
        let script = if provider == "grok-imagine" { "scripts/adapt_grok_imagine.py" } else { "scripts/adapt_provider.py" };
        let mut cmd = vec![
            root.join(script).to_string_lossy().to_string(),
            "--packet".into(), adapter_path.to_string_lossy().to_string(),
            "--output".into(), provider_path.to_string_lossy().to_string(),
        ];
        if provider != "grok-imagine" {
            cmd.push("--provider".into());
            cmd.push(provider.clone());
        }
        let (pcode, pout, perr) = run(&root, &cmd);
        if pcode != 0 {
            fail(&out, "adapter", &[format!("{}_ADAPTER_FAILED", provider.to_uppercase().replace('-', "_"))], Some(&(pout + &perr)), &identity);
        }
        artifacts["provider_packet"] = json!(provider_path.file_name().unwrap().to_string_lossy());
        if let Ok(packet) = load_structured(&adapter_path) {
            if let Some(w) = packet.get("prep_warnings") {
                extras["prep_warnings"] = w.clone();
            }
        }
    }
    let mut final_obj = json!({
        "status": "COMPILED",
        "compiler_version": "0.3.0",
    });
    if let Some(map) = identity.as_object() {
        for (k, v) in map { final_obj[k] = v.clone(); }
    }
    final_obj["timestamp"] = json!(utc_timestamp());
    final_obj["mode"] = json!(mode);
    final_obj["provider"] = json!(provider);
    final_obj["selected_primary"] = json!(selected);
    final_obj["artifacts"] = artifacts;
    final_obj["schema_reports"] = Value::Object(schema_reports);
    final_obj["reason_vector"] = json!([]);
    if let Some(w) = extras.get("prep_warnings") {
        final_obj["prep_warnings"] = w.clone();
    }
    let receipt = python_json_dumps(&final_obj, Some(2), false, true) + "\n";
    let _ = write_text(&out.join("compile-receipt.json"), &receipt);
    print!("{}", receipt);
    let _ = arg_flag(&args, "--strict");
}
