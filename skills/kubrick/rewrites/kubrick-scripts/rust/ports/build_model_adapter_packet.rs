include!("../common.rs");
include!("../path_safety.rs");
include!("../yaml_print.rs");

fn sibling(name: &str) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(name);
            if candidate.is_file() { return candidate; }
        }
    }
    PathBuf::from("/tmp/kubrick-rewrite-bin").join(name)
}

fn call_port(name: &str, call: &str, payload: &Value) -> Value {
    let output = std::process::Command::new(sibling(name))
        .args(["--call", call, "--json", &dumps_indent2(payload)])
        .output()
        .unwrap_or_else(|_| { eprintln!("build_model_adapter_packet could not run {name}"); std::process::exit(1); });
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        let _ = io::stdout().write_all(&output.stdout);
        std::process::exit(output.status.code().unwrap_or(1));
    }
    parse_json(String::from_utf8_lossy(&output.stdout).trim()).unwrap_or(Value::Null)
}

fn is_blank(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(v) => {
            let text = py_str(v).trim().to_lowercase();
            text.is_empty() || text == "none" || text == "not_computable"
        }
    }
}

fn field_label(field: &str) -> String {
    if field == "motif_ownership" { return "motif ownership".into(); }
    if let Some(stem) = field.strip_suffix("_states") {
        return format!("{} state", stem.replace('_', " "));
    }
    field.replace('_', " ")
}

fn split_clauses(text: &str) -> Vec<String> {
    text.split(';').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn dedupe_clauses(clauses: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    let mut ordered = Vec::new();
    for clause in clauses {
        for part in split_clauses(clause) {
            let key = part.to_lowercase();
            if seen.iter().any(|s| s == &key) { continue; }
            seen.push(key);
            ordered.push(part);
        }
    }
    ordered
}

fn join_clauses(clauses: &[String]) -> String {
    dedupe_clauses(clauses).join("; ")
}

fn render_name(key: &str, labels: &[(String, String)]) -> Option<String> {
    let name = key.trim();
    if name.is_empty() || is_blank(Some(&Value::Str(name.into()))) { return None; }
    if let Some((_, label)) = labels.iter().find(|(k, _)| k == name) {
        return Some(label.clone());
    }
    if name.starts_with("observed_") && name.len() > 9 && name[9..].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(name.to_string())
}

fn mapping_clauses(field: &str, mapping: &[(String, Value)], labels: &[(String, String)]) -> Vec<String> {
    let label = field_label(field);
    let mut keys: Vec<&(String, Value)> = mapping.iter().collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    let mut clauses = Vec::new();
    for (key, value) in keys {
        if is_blank(Some(value)) { continue; }
        let Some(rendered) = render_name(key, labels) else { continue };
        clauses.push(format!("{label} {rendered}: {}", py_str(value)));
    }
    clauses
}

fn string_items(value: Option<&Value>, prefix: &str) -> Vec<String> {
    match value {
        Some(Value::List(items)) => items.iter().filter(|item| !is_blank(Some(item))).map(|item| format!("{prefix}{}", py_str(item))).collect(),
        _ => vec![],
    }
}

fn frame_state_clauses(frame: &Value, labels: &[(String, String)]) -> Vec<String> {
    let mut clauses = Vec::new();
    for field in ["node_states", "motif_ownership", "object_states", "light_states", "material_states"] {
        let raw = frame.get(field).cloned().unwrap_or(Value::Map(vec![]));
        if let Value::Map(map) = raw {
            clauses.extend(mapping_clauses(field, &map, labels));
        }
    }
    clauses.extend(string_items(frame.get("residue"), "residue persists: "));
    clauses.extend(string_items(frame.get("residue_add"), "residue persists: "));
    clauses.extend(string_items(frame.get("required_mutations"), "required mutation: "));
    clauses.extend(string_items(frame.get("convergence_sites"), "convergence remains observable at "));
    dedupe_clauses(&clauses)
}

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(value) = frame.get(key) {
        if !matches!(value, Value::Null) { return Some(value); }
    }
    frame.get("provider_parameters").and_then(|p| p.get(key)).filter(|v| !matches!(v, Value::Null))
}

fn node_labels(graph: &Value) -> Vec<(String, String)> {
    let mut labels = Vec::new();
    let Some(Value::List(nodes)) = graph.get("nodes") else { return labels };
    for node in nodes {
        if node.as_map().is_none() { continue; }
        let Some(node_id) = node.get("id") else { continue };
        if matches!(node_id, Value::Null) { continue; }
        if is_blank(node.get("observed_form")) { continue; }
        labels.push((py_str(node_id), py_str(node.get("observed_form").unwrap()).trim().to_string()));
    }
    labels
}

fn copied_list(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.clone(),
        _ => vec![],
    }
}

fn fallback_frame(graph: &Value) -> Value {
    let mut states = Vec::new();
    if let Some(Value::List(nodes)) = graph.get("nodes") {
        for node in nodes {
            if node.as_map().is_none() { continue; }
            if let Some(id) = node.get("id") {
                if id.truthy() {
                    states.push((py_str(id), node.get("target_state").cloned().unwrap_or(Value::Null)));
                }
            }
        }
    }
    let mut sites = Vec::new();
    if let Some(Value::List(raw)) = graph.get("convergence_sites") {
        for site in raw {
            if site.as_map().is_none() { continue; }
            if let Some(id) = site.get("site_id") {
                if id.truthy() { sites.push(id.clone()); }
            }
        }
    }
    Value::Map(vec![
        ("frame_id".into(), Value::Str("frame-001".into())),
        ("node_states".into(), Value::Map(states)),
        ("motif_ownership".into(), Value::Map(vec![])),
        ("object_states".into(), Value::Map(vec![])),
        ("light_states".into(), Value::Map(vec![])),
        ("material_states".into(), Value::Map(vec![])),
        ("residue".into(), Value::List(copied_list(graph.get("residue")))),
        ("convergence_sites".into(), Value::List(sites)),
        ("prohibited_resets".into(), Value::List(vec![])),
    ])
}

fn shared_values(graph: &Value) -> Vec<Value> {
    let surface = graph.get("surface_output").cloned().unwrap_or(Value::Map(vec![]));
    if surface.as_map().is_none() { return vec![]; }
    let mut shared = Vec::new();
    for key in ["geometry", "light", "material"] {
        let values = surface.get(key).cloned().unwrap_or(Value::List(vec![]));
        if let Value::List(items) = values { shared.extend(items); }
    }
    shared
}

fn render_frame_prompt(shared: &[Value], frame: &Value, labels: &[(String, String)]) -> String {
    let mut clauses: Vec<String> = shared.iter().map(py_str).collect();
    clauses.extend(frame_state_clauses(frame, labels));
    let directed = call_port("film_grammar", "direction_clauses", &Value::Map(vec![("frame".into(), frame.clone())]));
    if let Some(items) = directed.as_list() {
        clauses.extend(items.iter().map(py_str));
    }
    let sentence_out = std::process::Command::new(sibling("prompt_action"))
        .args(["--call", "authored_sentence", "--json", &dumps_indent2(frame_field(frame, "action").unwrap_or(&Value::Null))])
        .output();
    if let Ok(output) = sentence_out {
        let sentence = String::from_utf8_lossy(&output.stdout).trim_end_matches('\n').to_string();
        if !sentence.is_empty() { clauses.push(sentence); }
    }
    let joined = join_clauses(&clauses);
    if joined.is_empty() { "evidenced frame state".into() } else { joined }
}

fn continuity_clauses(previous: &Value, labels: &[(String, String)], current: &Value) -> Vec<String> {
    let mut clauses = Vec::new();
    for field in ["motif_ownership", "object_states", "light_states", "material_states"] {
        let raw = previous.get(field).cloned().unwrap_or(Value::Map(vec![]));
        let Some(map) = raw.as_map() else { continue };
        let label = field_label(field);
        let mut keys: Vec<&(String, Value)> = map.iter().collect();
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        for (key, value) in keys {
            if let Some(Value::Map(next)) = current.get(field) {
                let next_value = next.iter().find(|(k, _)| k == key).map(|(_, v)| v).unwrap_or(value);
                if next_value != value { continue; }
            }
            if is_blank(Some(value)) { continue; }
            let Some(rendered) = render_name(key, labels) else { continue };
            clauses.push(format!("preserve prior {label} {rendered}: {}", py_str(value)));
        }
    }
    clauses.extend(string_items(previous.get("residue"), "do not remove residue: "));
    clauses
}

fn continuity_for_frame(lines: &[String], frame: &Value) -> Vec<String> {
    let raw = frame.get("prop_states").cloned().or_else(|| frame.get("provider_parameters").and_then(|p| p.get("prop_states").cloned()));
    let Some(Value::Map(props)) = raw else { return lines.to_vec() };
    let names: Vec<String> = props.iter().map(|(k, _)| k.trim().to_lowercase()).filter(|k| !k.is_empty()).collect();
    if names.is_empty() { return lines.to_vec(); }
    lines.iter().filter(|line| {
        let head = line.split(':').next().unwrap_or("").to_lowercase();
        let tokens: Vec<&str> = head.split_whitespace().collect();
        !(tokens.iter().any(|t| *t == "prior") && names.iter().any(|n| tokens.iter().any(|t| *t == n)))
    }).cloned().collect()
}

fn node_state_constraints(frame: &Value, labels: &[(String, String)]) -> Vec<String> {
    let raw = frame.get("node_states").cloned().unwrap_or(Value::Map(vec![]));
    let Some(map) = raw.as_map() else { return vec![] };
    let mut keys: Vec<&(String, Value)> = map.iter().collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    let mut clauses = Vec::new();
    for (key, value) in keys {
        if is_blank(Some(value)) { continue; }
        let Some(rendered) = render_name(key, labels) else { continue };
        clauses.push(format!("node state {rendered}: {}", py_str(value)));
    }
    clauses
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) => {
            let t = s.trim();
            if t.is_empty() { vec![] } else { vec![t.to_string()] }
        }
        Some(Value::List(items)) => items.iter().filter_map(|item| {
            let s = py_str(item);
            let t = s.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        }).collect(),
        _ => vec![],
    }
}

fn unique_casefolded(items: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    let mut ordered = Vec::new();
    for item in items {
        let key = item.to_lowercase();
        if key.is_empty() || seen.iter().any(|s| s == &key) { continue; }
        seen.push(key);
        ordered.push(item.clone());
    }
    ordered
}

fn strip_lock(text: &str) -> String {
    let t = text.trim();
    let lower = t.to_lowercase();
    for prefix in ["character-lock:", "identity-lock:", "identity:"] {
        if lower.starts_with(prefix) { return t[prefix.len()..].trim().to_string(); }
    }
    t.to_string()
}

fn negative_form(lock: &str) -> Option<String> {
    let text = strip_lock(lock);
    let lower = text.to_lowercase();
    if lower.starts_with("no ") || lower.starts_with("without ") { Some(text) } else { None }
}

fn carried_shared(graph: &Value) -> Vec<(String, Value)> {
    let locks = call_port("brief_constraints", "collect_character_locks", graph)
        .as_list().cloned().unwrap_or_default().into_iter().map(|v| py_str(&v)).collect::<Vec<_>>();
    let mut forms = vec!["no named esoterica".into(), "no unexplained motif reset".into(), "no continuity-breaking ownership change".into()];
    for lock in &locks {
        if let Some(form) = negative_form(lock) { forms.push(form); }
    }
    let mut extra = vec![("negative_constraints".into(), Value::List(unique_casefolded(&forms).into_iter().map(Value::Str).collect()))];
    if !locks.is_empty() {
        extra.push(("character_locks".into(), Value::List(locks.into_iter().map(Value::Str).collect())));
    }
    if let Value::Str(ratio) = call_port("brief_constraints", "aspect_ratio_from", graph) {
        if !ratio.is_empty() { extra.push(("aspect_ratio".into(), Value::Str(ratio))); }
    }
    let constraints = string_list(graph.get("production_constraints"));
    if !constraints.is_empty() {
        extra.push(("production_constraints".into(), Value::List(constraints.into_iter().map(Value::Str).collect())));
    }
    extra
}

fn load_doc(path: &str) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|_| emit_missing(path));
    let data = if path.ends_with(".json") {
        parse_json(&text).unwrap_or(Value::Null)
    } else {
        parse_yaml(&text).unwrap_or(Value::Map(vec![]))
    };
    if data.as_map().is_some() { data } else { Value::Map(vec![]) }
}

fn build(graph: &Value, storyboard: Option<&Value>, provider: &str) -> Value {
    let mut errors: Vec<String> = Vec::new();
    let status = graph.get("validation").and_then(|v| v.get("status")).and_then(|v| v.as_str()).unwrap_or("");
    if status != "VALID" { errors.push("source graph is not VALID".into()); }
    let graph_id = graph.get("graph_id").cloned().unwrap_or(Value::Null);
    if !graph_id.truthy() { errors.push("source graph_id missing".into()); }
    let labels = node_labels(graph);
    let shared = shared_values(graph);
    let source_frames = match storyboard.and_then(|s| s.get("frames")) {
        Some(Value::List(items)) if !items.is_empty() => items.clone(),
        _ => vec![fallback_frame(graph)],
    };
    let mapping_frames: Vec<Value> = source_frames.iter().filter(|f| f.as_map().is_some()).cloned().collect();
    let document = call_port("planning_fields", "document_from_sources", &Value::Map(vec![
        ("graph".into(), graph.clone()),
        ("storyboard".into(), storyboard.cloned().unwrap_or(Value::Null)),
    ]));
    let bases: Vec<Value> = mapping_frames.iter().map(|frame| Value::Str(render_frame_prompt(&shared, frame, &labels))).collect();
    let enriched = call_port("shot_plan", "enrich_prompts", &Value::Map(vec![
        ("document".into(), document.clone()),
        ("frames".into(), Value::List(mapping_frames.clone())),
        ("provider".into(), Value::Str(provider.into())),
        ("bases".into(), Value::List(bases)),
    ]));
    let prompts = enriched.as_list().and_then(|i| i.first()).and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let prep = enriched.as_list().and_then(|i| i.get(1)).cloned().unwrap_or(Value::Map(vec![]));
    let mut frames = Vec::new();
    let mut previous: Option<Value> = None;
    for (frame, prompt) in mapping_frames.iter().zip(prompts.iter()) {
        let raw = if let Some(prev) = &previous { continuity_clauses(prev, &labels, frame) } else { vec![] };
        let continuity = continuity_for_frame(&raw, frame);
        let frame_id = frame.get("frame_id").cloned().unwrap_or(Value::Str(format!("frame-{:03}", frames.len() + 1)));
        let prompt_text = py_str(prompt);
        let params = call_port("shot_plan", "prompted_parameters", &Value::Map(vec![("frame".into(), frame.clone())]));
        frames.push(Value::Map(vec![
            ("frame_id".into(), frame_id),
            ("prompt".into(), Value::Str(if prompt_text.is_empty() { "evidenced frame state".into() } else { prompt_text })),
            ("state_constraints".into(), Value::List(node_state_constraints(frame, &labels).into_iter().map(Value::Str).collect())),
            ("continuity_from_previous".into(), Value::List(continuity.into_iter().map(Value::Str).collect())),
            ("provider_parameters".into(), params),
        ]));
        previous = Some(frame.clone());
    }
    if let Some(Value::List(prep_errors)) = prep.get("errors") {
        errors.extend(prep_errors.iter().map(py_str));
    }
    if frames.is_empty() { errors.push("no frames available for adaptation".into()); }
    let mut prohibited = Vec::new();
    for frame in &source_frames {
        if frame.as_map().is_none() { continue; }
        let raw = frame.get("prohibited_resets").cloned().unwrap_or(Value::List(vec![]));
        if let Value::List(items) = raw {
            for item in items {
                let text = py_str(&item);
                if !prohibited.iter().any(|p| p == &text) { prohibited.push(text); }
            }
        }
    }
    prohibited.sort();
    let mut shared_constraints = vec![
        ("visual_identity".into(), Value::List(shared)),
        ("continuity_rules".into(), Value::List(vec![
            Value::Str("preserve graph identity".into()),
            Value::Str("preserve residue".into()),
            Value::Str("preserve ownership until explicitly changed".into()),
        ])),
        ("prohibited_resets".into(), Value::List(prohibited.into_iter().map(Value::Str).collect())),
    ];
    shared_constraints.extend(carried_shared(graph));
    let packet = Value::Map(vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("adapter_id".into(), Value::Str(format!("kubrick-{provider}-adapter-v1"))),
        ("provider".into(), Value::Str(provider.into())),
        ("source_graph_id".into(), if graph_id.truthy() { graph_id } else { Value::Str("unknown".into()) }),
        ("mode".into(), Value::Str(if storyboard.is_some() { "storyboard".into() } else { "single-frame".into() })),
        ("shared_constraints".into(), Value::Map(shared_constraints)),
        ("frames".into(), Value::List(frames)),
        ("private_state_policy".into(), Value::Map(vec![
            ("graph_mutation_allowed".into(), Value::Bool(false)),
            ("pattern_links_exposed".into(), Value::Bool(false)),
            ("lexicon_links_exposed".into(), Value::Bool(false)),
        ])),
        ("validation".into(), Value::Map(vec![
            ("status".into(), Value::Str(if errors.is_empty() { "VALID".into() } else { "INVALID".into() })),
            ("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())),
            ("warnings".into(), Value::List(vec![])),
        ])),
    ]);
    let mut sections = vec![
        ("prep_warnings".into(), prep.get("warnings").cloned().unwrap_or(Value::List(vec![]))),
        ("technique_suggestions".into(), prep.get("techniques").cloned().unwrap_or(Value::List(vec![]))),
    ];
    for key in ["characters", "props", "location", "counts", "locks", "keep", "short_beat_threshold_seconds"] {
        if let Some(value) = document.get(key) {
            sections.push((key.into(), value.clone()));
        }
    }
    let prep_fields = call_port("planning_fields", "prep_fields", &document);
    if let Some(map) = prep_fields.as_map() { sections.extend(map.clone()); }
    let mut attached = call_port("shot_plan", "attach_plan", &Value::Map(vec![
        ("payload".into(), packet),
        ("sections".into(), Value::Map(sections)),
    ]));
    if matches!(document.get("strict"), Some(Value::Bool(true))) {
        if let Value::Map(map) = &mut attached {
            map_set(map, "strict", Value::Bool(true));
        }
    }
    attached
}

fn help_text() -> &'static str {
    "usage: build_model_adapter_packet.py [-h] --graph GRAPH\n                                     [--storyboard STORYBOARD]\n                                     [--provider PROVIDER] [--output OUTPUT]\n\noptions:\n  -h, --help            show this help message and exit\n  --graph GRAPH\n  --storyboard STORYBOARD\n  --provider PROVIDER\n  --output OUTPUT\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("usage: build_model_adapter_packet.py [-h] --graph GRAPH\n                                     [--storyboard STORYBOARD]\n                                     [--provider PROVIDER] [--output OUTPUT]\n");
    eprintln!("build_model_adapter_packet.py: error: {message}");
    std::process::exit(2);
}

fn emit_missing(path: &str) -> ! {
    let root = skill_root();
    let script = root.join("scripts/build_model_adapter_packet.py");
    let module = root.join("src/kubrick/adapters/build_model_adapter_packet.py");
    let probe = format!("import traceback\nfrom pathlib import Path\ntry:\n    Path({path:?}).read_text(encoding='utf-8')\nexcept Exception:\n    print(traceback.format_exc(), end='')\n");
    let pathlib = std::process::Command::new("python3").args(["-c", &probe]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let body = pathlib.lines().skip_while(|line| !line.contains("pathlib.py")).collect::<Vec<_>>().join("\n");
    eprint!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    runpy.run_module(\"kubrick.adapters.build_model_adapter_packet\", run_name=\"__main__\")\n  File \"<frozen runpy>\", line 229, in run_module\n  File \"<frozen runpy>\", line 88, in _run_code\n  File \"{}\", line 219, in <module>\n    main()\n  File \"{}\", line 209, in main\n    packet = build(load(args.graph), storyboard, args.provider)\n                   ^^^^^^^^^^^^^^^^\n  File \"{}\", line 29, in load\n    return json_or_yaml(p)\n           ^^^^^^^^^^^^^^^\n  File \"{}\", line 33, in json_or_yaml\n    text = path.read_text(encoding=\"utf-8\")\n           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n{}\n",
        script.display(), module.display(), module.display(), module.display(), module.display(), body
    );
    std::process::exit(1);
}

fn main() {
    let yaml_ok = std::process::Command::new("python3").args(["-c", "import yaml"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if !yaml_ok {
        eprintln!("pyyaml required");
        std::process::exit(1);
    }
    let argv = args();
    if flag_present(&argv, "-h") || flag_present(&argv, "--help") {
        print!("{}", help_text());
        return;
    }
    let mut graph = None;
    let mut storyboard = None;
    let mut provider = "generic".to_string();
    let mut output = None;
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--graph" => { i += 1; if i >= argv.len() { usage_error("argument --graph: expected one argument"); } graph = Some(argv[i].clone()); }
            "--storyboard" => { i += 1; if i >= argv.len() { usage_error("argument --storyboard: expected one argument"); } storyboard = Some(argv[i].clone()); }
            "--provider" => { i += 1; if i >= argv.len() { usage_error("argument --provider: expected one argument"); } provider = argv[i].clone(); }
            "--output" => { i += 1; if i >= argv.len() { usage_error("argument --output: expected one argument"); } output = Some(argv[i].clone()); }
            other => {
                if graph.is_none() { usage_error("the following arguments are required: --graph"); }
                usage_error(&format!("unrecognized arguments: {other}"));
            }
        }
        i += 1;
    }
    let Some(graph_path) = graph else { usage_error("the following arguments are required: --graph") };
    let board = storyboard.as_ref().map(|path| load_doc(path));
    let packet = build(&load_doc(&graph_path), board.as_ref(), &provider);
    let rendered = pyyaml_dump(&packet);
    if let Some(path) = output {
        let payload = Value::Map(vec![
            ("path".into(), Value::Str(path)),
            ("text".into(), Value::Str(rendered)),
        ]);
        let result = std::process::Command::new(sibling("io_safety"))
            .args(["--call", "write_text_bounded", "--json", &dumps_indent2(&payload)])
            .output();
        if let Ok(result) = result {
            if !result.status.success() {
                let _ = io::stderr().write_all(&result.stderr);
                std::process::exit(result.status.code().unwrap_or(1));
            }
        }
    } else {
        print!("{rendered}");
        println!();
    }
    let status = packet.get("validation").and_then(|v| v.get("status")).and_then(|v| v.as_str()).unwrap_or("");
    std::process::exit(if status == "VALID" { 0 } else { 1 });
}
