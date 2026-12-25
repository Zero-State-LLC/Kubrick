include!("../common.rs");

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
        .args(["--call", call, "--json", &dumps_sorted_compact(payload)])
        .output()
        .unwrap_or_else(|_| { eprintln!("storyboard_prompts could not run {name}"); std::process::exit(1); });
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        let _ = io::stdout().write_all(&output.stdout);
        std::process::exit(output.status.code().unwrap_or(1));
    }
    parse_json(String::from_utf8_lossy(&output.stdout).trim()).unwrap_or(Value::Null)
}

fn call_action(value: &Value) -> Value {
    let output = std::process::Command::new(sibling("prompt_action"))
        .args(["--call", "structured_action", "--json", &dumps_sorted_compact(value)])
        .output()
        .unwrap_or_else(|_| { eprintln!("storyboard_prompts could not run prompt_action"); std::process::exit(1); });
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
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

fn as_float(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Bool(_)) | None | Some(Value::Null) => None,
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        Some(Value::Str(s)) => s.parse().ok(),
        _ => None,
    }
}

fn num_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.is_finite() { Value::Float(n) } else { Value::Float(n) }
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) => {
            let t = s.trim();
            if t.is_empty() || t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("not_computable") { vec![] } else { vec![t.to_string()] }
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
    if name.starts_with("observed_") && name[9..].chars().all(|c| c.is_ascii_digit()) && name.len() > 9 {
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
        if let Some(Value::Map(map)) = frame.get(field) {
            clauses.extend(mapping_clauses(field, map, labels));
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

fn labels_from_document(data: &Value) -> Vec<(String, String)> {
    let mut labels: Vec<(String, String)> = Vec::new();
    if let Some(Value::Map(raw)) = data.get("node_labels") {
        for (key, value) in raw {
            if !is_blank(Some(value)) {
                labels.push((key.clone(), py_str(value).trim().to_string()));
            }
        }
    }
    if let Some(Value::List(nodes)) = data.get("nodes") {
        for node in nodes {
            if node.as_map().is_none() { continue; }
            let Some(node_id) = node.get("id") else { continue };
            if matches!(node_id, Value::Null) { continue; }
            let form = node.get("observed_form");
            if is_blank(form) { continue; }
            let key = py_str(node_id);
            if !labels.iter().any(|(k, _)| k == &key) {
                labels.push((key, py_str(form.unwrap()).trim().to_string()));
            }
        }
    }
    let forms = data.get("observed_forms").or_else(|| data.get("observable_evidence"));
    if let Some(Value::List(items)) = forms {
        for (offset, form) in items.iter().enumerate() {
            let index = offset + 1;
            if let Some(map) = form.as_map() {
                let node_id = match form.get("id") {
                    Some(Value::Null) | None => format!("observed_{index}"),
                    Some(v) => {
                        let s = py_str(v);
                        if s.is_empty() { format!("observed_{index}") } else { s }
                    }
                };
                let text = form.get("observed_form").or_else(|| form.get("form"));
                if !is_blank(text) && !labels.iter().any(|(k, _)| k == &node_id) {
                    labels.push((node_id, py_str(text.unwrap()).trim().to_string()));
                }
                let _ = map;
            } else if !is_blank(Some(form)) {
                let key = format!("observed_{index}");
                if !labels.iter().any(|(k, _)| k == &key) {
                    labels.push((key, py_str(form).trim().to_string()));
                }
            }
        }
    }
    labels
}

fn parse_document(text: &str) -> Value {
    let stripped = text.trim();
    if stripped.is_empty() { return Value::Null; }
    if stripped.starts_with('{') || stripped.starts_with('[') {
        return parse_json(stripped).unwrap_or(Value::Null);
    }
    let yaml_ok = std::process::Command::new("python3").args(["-c", "import yaml"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if !yaml_ok { return Value::Null; }
    parse_yaml(stripped).unwrap_or(Value::Null)
}

fn is_storyboard(data: &Value) -> bool {
    let Some(Value::List(frames)) = data.get("frames") else { return false };
    if frames.is_empty() || frames.iter().any(|f| f.as_map().is_none()) { return false; }
    let has_states = frames.iter().any(|f| f.get("node_states").is_some());
    let has_prompt = frames.iter().any(|f| f.get("prompt").is_some());
    has_states && !has_prompt
}

fn frame_duration(frame: &Value, default: f64) -> f64 {
    let mut sources = Vec::new();
    if let Some(params) = frame.get("provider_parameters") {
        if params.as_map().is_some() { sources.push(params); }
    }
    sources.push(frame);
    for source in sources {
        for key in ["duration_seconds", "durationSeconds", "duration"] {
            let Some(value) = source.get(key) else { continue };
            if matches!(value, Value::Null) || matches!(value, Value::Str(s) if s.is_empty()) { continue; }
            return as_float(Some(value)).unwrap_or(default);
        }
    }
    default
}

fn negatives(frame: &Value) -> Vec<String> {
    match frame.get("negative_constraints") {
        Some(Value::List(items)) if !items.is_empty() => items.iter().filter(|item| !is_blank(Some(item))).map(py_str).collect(),
        _ => vec!["named occult labels".into(), "geometry reset".into(), "residue erasure".into()],
    }
}

fn residue(frame: &Value) -> Vec<String> {
    let raw = match frame.get("residue") {
        Some(Value::List(items)) if !items.is_empty() => Some(items),
        _ => frame.get("residue_add").and_then(|v| v.as_list()),
    };
    let Some(items) = raw else { return vec![] };
    items.iter().filter(|item| !is_blank(Some(item))).map(py_str).take(3).collect()
}

fn end_summary(frame: &Value, prompt: &str) -> String {
    if let Some(Value::List(items)) = frame.get("required_mutations") {
        for item in items {
            if !is_blank(Some(item)) { return py_str(item).trim().to_string(); }
        }
    }
    if !prompt.trim().is_empty() { return prompt.trim().to_string(); }
    "evidenced frame state".into()
}

fn shared_identity(data: &Value) -> Vec<String> {
    let Some(surface) = data.get("surface_output") else { return vec![] };
    if surface.as_map().is_none() { return vec![]; }
    let mut shared = Vec::new();
    for key in ["geometry", "light", "material"] {
        if let Some(Value::List(items)) = surface.get(key) {
            for item in items {
                if !is_blank(Some(item)) { shared.push(py_str(item)); }
            }
        }
    }
    shared
}

fn provider_name(data: &Value) -> String {
    match data.get("provider") {
        Some(Value::Str(s)) if !s.trim().is_empty() => s.trim().to_string(),
        _ => "generic".into(),
    }
}

fn render_frame_prompt(shared: &[String], frame: &Value, labels: &[(String, String)]) -> String {
    let mut clauses: Vec<String> = shared.to_vec();
    clauses.extend(frame_state_clauses(frame, labels));
    let directed = call_port("film_grammar", "direction_clauses", &Value::Map(vec![("frame".into(), frame.clone())]));
    if let Some(items) = directed.as_list() {
        clauses.extend(items.iter().map(py_str));
    }
    let sentence_out = std::process::Command::new(sibling("prompt_action"))
        .args(["--call", "authored_sentence", "--json", &dumps_sorted_compact(frame_field(frame, "action").unwrap_or(&Value::Null))])
        .output();
    if let Ok(output) = sentence_out {
        let sentence = String::from_utf8_lossy(&output.stdout).trim_end_matches('\n').to_string();
        if !sentence.is_empty() { clauses.push(sentence); }
    }
    let joined = join_clauses(&clauses);
    if joined.is_empty() { "evidenced frame state".into() } else { joined }
}

fn enriched(data: &Value, frames: &[Value], provider: &str, shared: &[String], labels: &[(String, String)], duration: f64) -> (Vec<String>, Value) {
    let aliases = call_port("prompt_lint", "brand_aliases", &Value::Map(vec![("document".into(), data.clone())]));
    let mut bases = Vec::new();
    for frame in frames {
        let text = render_frame_prompt(shared, frame, labels);
        let rewritten = call_port("prompt_lint", "rewrite_surface", &Value::Map(vec![
            ("text".into(), Value::Str(text)),
            ("aliases".into(), aliases.clone()),
        ]));
        let prompt = rewritten.as_list().and_then(|i| i.first()).map(py_str).unwrap_or_default();
        bases.push(prompt);
    }
    let result = call_port("shot_plan", "enrich_prompts", &Value::Map(vec![
        ("document".into(), data.clone()),
        ("frames".into(), Value::List(frames.to_vec())),
        ("provider".into(), Value::Str(provider.into())),
        ("default_duration".into(), Value::Float(duration)),
        ("bases".into(), Value::List(bases.into_iter().map(Value::Str).collect())),
    ]));
    let prompts = result.as_list().and_then(|i| i.first()).and_then(|v| v.as_list()).cloned().unwrap_or_default().into_iter().map(|v| py_str(&v)).collect();
    let prep = result.as_list().and_then(|i| i.get(1)).cloned().unwrap_or(Value::Map(vec![]));
    (prompts, prep)
}

fn shot_action(frame: &Value, summary: &str) -> Value {
    let mut parsed = call_action(frame_field(frame, "action").unwrap_or(&Value::Null));
    if parsed.get("path_or_change").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        if let Value::Map(map) = &mut parsed {
            map_set(map, "path_or_change", Value::Str(summary.into()));
        }
    }
    let mut kept = Vec::new();
    if let Some(map) = parsed.as_map() {
        for (k, v) in map {
            if v.truthy() { kept.push((k.clone(), v.clone())); }
        }
    }
    Value::Map(kept)
}

fn document_text(data: &Value) -> Option<String> {
    let locks = string_list(data.get("character_locks"));
    let constraints = string_list(data.get("production_constraints"));
    let aspect = data.get("aspect_ratio").or_else(|| data.get("aspectRatio"));
    let aspect_str = aspect.and_then(|v| v.as_str());
    if locks.is_empty() && constraints.is_empty() && aspect_str.is_none() { return None; }
    let mut payload = Vec::new();
    if !locks.is_empty() { payload.push(("character_locks".into(), Value::List(locks.into_iter().map(Value::Str).collect()))); }
    if !constraints.is_empty() { payload.push(("production_constraints".into(), Value::List(constraints.into_iter().map(Value::Str).collect()))); }
    if let Some(aspect) = aspect_str {
        if !aspect.trim().is_empty() { payload.push(("aspect_ratio".into(), Value::Str(aspect.trim().into()))); }
    }
    Some(dumps_py(&Value::Map(payload)))
}

fn dumps_py(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => format!("[{}]", items.iter().map(dumps_py).collect::<Vec<_>>().join(", ")),
        Value::Map(items) => format!("{{{}}}", items.iter().map(|(k, val)| format!("{}: {}", json_escape_ascii(k), dumps_py(val))).collect::<Vec<_>>().join(", ")),
    }
}

fn json_escape_ascii(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 || (c as u32) > 126 => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn strip_lock(text: &str) -> String {
    let t = text.trim();
    let lower = t.to_lowercase();
    for prefix in ["character-lock:", "identity-lock:", "identity:"] {
        if lower.starts_with(prefix) {
            return t[prefix.len()..].trim().to_string();
        }
    }
    t.to_string()
}

fn negative_form(lock: &str) -> Option<String> {
    let text = strip_lock(lock);
    let lower = text.to_lowercase();
    if lower.starts_with("no ") || lower.starts_with("without ") { Some(text) } else { None }
}

fn collect_character_locks(source: &Value) -> Vec<String> {
    let found = call_port("brief_constraints", "collect_character_locks", source);
    found.as_list().cloned().unwrap_or_default().into_iter().map(|v| py_str(&v)).collect()
}

fn aspect_ratio_from(source: &Value) -> Option<String> {
    match call_port("brief_constraints", "aspect_ratio_from", source) {
        Value::Str(s) if !s.is_empty() => Some(s),
        _ => None,
    }
}

fn load_mapping(text: &str) -> Value {
    let stripped = text.trim();
    if stripped.is_empty() { return Value::Map(vec![]); }
    let loaded = if stripped.starts_with('{') || stripped.starts_with('[') {
        parse_json(stripped).unwrap_or(Value::Null)
    } else {
        parse_document(stripped)
    };
    match loaded {
        Value::Map(items) => Value::Map(items.into_iter().map(|(k, v)| (k, v)).collect()),
        _ => Value::Map(vec![]),
    }
}

fn attach_shot_locks(shot: &mut Value, text: &str) {
    let mapping = load_mapping(text);
    let locks = collect_character_locks(&mapping);
    let constraints = string_list(mapping.get("production_constraints"));
    let aspect = aspect_ratio_from(&mapping);
    let mut unique_locks = unique_casefolded(&locks);
    let _ = constraints;
    if !unique_locks.is_empty() {
        if let Value::Map(map) = shot {
            map_set(map, "character_locks", Value::List(unique_locks.iter().cloned().map(Value::Str).collect()));
            let existing = match map.iter().find(|(k, _)| k == "negative_constraints").map(|(_, v)| v) {
                Some(Value::List(items)) => items.iter().map(py_str).collect::<Vec<_>>(),
                _ => vec![],
            };
            let mut forms = existing;
            for lock in &unique_locks {
                if let Some(form) = negative_form(lock) { forms.push(form); }
            }
            map_set(map, "negative_constraints", Value::List(unique_casefolded(&forms).into_iter().map(Value::Str).collect()));
        }
    }
    if let Some(ratio) = aspect {
        if let Value::Map(map) = shot {
            map_set(map, "aspect_ratio", Value::Str(ratio));
        }
    }
    let _ = &mut unique_locks;
}

fn apply_document_locks(data: &Value, shots: &mut [Value]) {
    if shots.is_empty() { return; }
    let Some(text) = document_text(data) else { return };
    for shot in shots { attach_shot_locks(shot, &text); }
}

fn shots_from_document(data: &Value, duration: f64) -> Vec<Value> {
    let labels = labels_from_document(data);
    let frames: Vec<Value> = match data.get("frames") {
        Some(Value::List(items)) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => return vec![],
    };
    let (prompts, _) = enriched(data, &frames, &provider_name(data), &[], &labels, duration);
    let source_id = py_str(data.get("graph_id").or_else(|| data.get("storyboard_id")).unwrap_or(&Value::Str("storyboard".into())));
    let mut shots = Vec::new();
    for (frame, prompt) in frames.iter().zip(prompts.iter()) {
        let summary = end_summary(frame, prompt);
        let shot_id = match frame.get("frame_id") {
            Some(Value::Null) | None => format!("frame-{:03}", shots.len() + 1),
            Some(v) if !v.truthy() => format!("frame-{:03}", shots.len() + 1),
            Some(v) => py_str(v),
        };
        let camera = call_port("film_grammar", "shot_camera", &Value::Map(vec![("frame".into(), frame.clone())]));
        shots.push(Value::Map(vec![
            ("shot_id".into(), Value::Str(shot_id)),
            ("source_state_id".into(), Value::Str(source_id.clone())),
            ("duration_seconds".into(), num_value(frame_duration(frame, duration))),
            ("prompt".into(), Value::Str(prompt.clone())),
            ("start_state".into(), Value::Map(vec![("summary".into(), Value::Str(summary.clone())), ("observable".into(), Value::Str(prompt.clone()))])),
            ("action".into(), shot_action(frame, &summary)),
            ("camera".into(), camera),
            ("end_state".into(), Value::Map(vec![("summary".into(), Value::Str(summary)), ("residue".into(), Value::List(residue(frame).into_iter().map(Value::Str).collect()))])),
            ("continuity_invariants".into(), Value::List(vec![Value::Str("preserve_identity".into()), Value::Str("preserve_residue".into())])),
            ("negative_constraints".into(), Value::List(negatives(frame).into_iter().map(Value::Str).collect())),
        ]));
    }
    apply_document_locks(data, &mut shots);
    shots
}

fn node_state_constraints(frame: &Value, labels: &[(String, String)]) -> Vec<String> {
    let Some(Value::Map(raw)) = frame.get("node_states") else { return vec![] };
    let mut keys: Vec<&(String, Value)> = raw.iter().collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    let mut clauses = Vec::new();
    for (key, value) in keys {
        if is_blank(Some(value)) { continue; }
        let Some(rendered) = render_name(key, labels) else { continue };
        clauses.push(format!("node state {rendered}: {}", py_str(value)));
    }
    clauses
}

fn carried_shared(data: &Value) -> Vec<(String, Value)> {
    let locks = collect_character_locks(data);
    let mut forms = vec!["no named esoterica".into(), "no unexplained motif reset".into(), "no continuity-breaking ownership change".into()];
    for lock in &locks {
        if let Some(form) = negative_form(lock) { forms.push(form); }
    }
    let mut extra = vec![("negative_constraints".into(), Value::List(unique_casefolded(&forms).into_iter().map(Value::Str).collect()))];
    if !locks.is_empty() {
        extra.push(("character_locks".into(), Value::List(locks.into_iter().map(Value::Str).collect())));
    }
    if let Some(ratio) = aspect_ratio_from(data) {
        extra.push(("aspect_ratio".into(), Value::Str(ratio)));
    }
    let constraints = string_list(data.get("production_constraints"));
    if !constraints.is_empty() {
        extra.push(("production_constraints".into(), Value::List(constraints.into_iter().map(Value::Str).collect())));
    }
    extra
}

fn adapter_packet_from_document(data: &Value, provider: &str) -> Value {
    let labels = labels_from_document(data);
    let shared = shared_identity(data);
    let frames: Vec<Value> = match data.get("frames") {
        Some(Value::List(items)) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => vec![],
    };
    let (prompts, prep) = enriched(data, &frames, provider, &shared, &labels, 8.0);
    let mut frames_out = Vec::new();
    for (frame, prompt) in frames.iter().zip(prompts.iter()) {
        let frame_id = match frame.get("frame_id") {
            Some(Value::Null) | None => format!("frame-{:03}", frames_out.len() + 1),
            Some(v) if !v.truthy() => format!("frame-{:03}", frames_out.len() + 1),
            Some(v) => py_str(v),
        };
        let params = call_port("shot_plan", "prompted_parameters", &Value::Map(vec![("frame".into(), frame.clone())]));
        frames_out.push(Value::Map(vec![
            ("frame_id".into(), Value::Str(frame_id)),
            ("prompt".into(), Value::Str(if prompt.is_empty() { "evidenced frame state".into() } else { prompt.clone() })),
            ("state_constraints".into(), Value::List(node_state_constraints(frame, &labels).into_iter().map(Value::Str).collect())),
            ("continuity_from_previous".into(), Value::List(vec![])),
            ("provider_parameters".into(), params),
        ]));
    }
    let graph_id = py_str(data.get("graph_id").or_else(|| data.get("storyboard_id")).unwrap_or(&Value::Str("storyboard".into())));
    let mut errors = prep.get("errors").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    if frames_out.is_empty() { errors.push(Value::Str("no frames available for adaptation".into())); }
    let status = if !frames_out.is_empty() && errors.is_empty() { "VALID" } else { "INVALID" };
    let mut constraints = vec![
        ("visual_identity".into(), Value::List(shared.into_iter().map(Value::Str).collect())),
        ("continuity_rules".into(), Value::List(vec![
            Value::Str("preserve graph identity".into()),
            Value::Str("preserve residue".into()),
            Value::Str("preserve ownership until explicitly changed".into()),
        ])),
        ("prohibited_resets".into(), Value::List(vec![])),
    ];
    constraints.extend(carried_shared(data));
    let mut packet = vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("adapter_id".into(), Value::Str(format!("kubrick-{provider}-adapter-v1"))),
        ("provider".into(), Value::Str(provider.into())),
        ("source_graph_id".into(), Value::Str(graph_id)),
        ("mode".into(), Value::Str("storyboard".into())),
        ("title".into(), data.get("title").cloned().unwrap_or(Value::Null)),
        ("brief".into(), data.get("brief").cloned().unwrap_or(Value::Null)),
        ("style".into(), data.get("style").cloned().unwrap_or(Value::Null)),
        ("shared_constraints".into(), Value::Map(constraints)),
        ("frames".into(), Value::List(frames_out.clone())),
        ("private_state_policy".into(), Value::Map(vec![
            ("graph_mutation_allowed".into(), Value::Bool(false)),
            ("pattern_links_exposed".into(), Value::Bool(false)),
            ("lexicon_links_exposed".into(), Value::Bool(false)),
        ])),
        ("validation".into(), Value::Map(vec![
            ("status".into(), Value::Str(status.into())),
            ("errors".into(), Value::List(errors)),
            ("warnings".into(), Value::List(vec![])),
        ])),
    ];
    let mut sections = vec![
        ("prep_warnings".into(), prep.get("warnings").cloned().unwrap_or(Value::List(vec![]))),
        ("technique_suggestions".into(), prep.get("techniques").cloned().unwrap_or(Value::List(vec![]))),
    ];
    for key in ["characters", "props", "location", "counts"] {
        if let Some(value) = data.get(key) {
            if value.as_map().is_some() { sections.push((key.into(), value.clone())); }
        }
    }
    if let Some(Value::List(locks)) = data.get("locks") {
        if !locks.is_empty() { sections.push(("locks".into(), Value::List(locks.clone()))); }
    }
    if let Some(threshold) = data.get("short_beat_threshold_seconds") {
        if matches!(threshold, Value::Int(_) | Value::Float(_)) {
            sections.push(("short_beat_threshold_seconds".into(), threshold.clone()));
        }
    }
    let prep_fields = call_port("planning_fields", "prep_fields", data);
    if let Some(map) = prep_fields.as_map() {
        sections.extend(map.clone());
    }
    let attached = call_port("shot_plan", "attach_plan", &Value::Map(vec![
        ("payload".into(), Value::Map(packet.clone())),
        ("sections".into(), Value::Map(sections)),
    ]));
    packet = attached.as_map().cloned().unwrap_or(packet);
    if matches!(data.get("strict"), Some(Value::Bool(true))) {
        map_set(&mut packet, "strict", Value::Bool(true));
    }
    Value::Map(packet)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let document = payload.get("document").cloned().unwrap_or(payload.clone());
    let duration = as_float(payload.get("duration")).unwrap_or(8.0);
    let result = match call.as_str() {
        "parse_document" => parse_document(payload.get("text").and_then(|v| v.as_str()).unwrap_or("")),
        "is_storyboard" => Value::Bool(is_storyboard(payload.get("data").unwrap_or(&document))),
        "labels_from_document" => Value::Map(labels_from_document(&document).into_iter().map(|(k, v)| (k, Value::Str(v))).collect()),
        "shots_from_document" => Value::List(shots_from_document(&document, duration)),
        "shots_from_text" => {
            let text = payload.get("text").and_then(|v| v.as_str());
            match text {
                None => Value::Null,
                Some(text) if text.trim().is_empty() => Value::Null,
                Some(text) => {
                    let data = parse_document(text);
                    if !is_storyboard(&data) || data.as_map().is_none() { Value::Null } else { Value::List(shots_from_document(&data, duration)) }
                }
            }
        }
        "adapter_packet_from_document" => adapter_packet_from_document(&document, payload.get("provider").and_then(|v| v.as_str()).unwrap_or("generic")),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
