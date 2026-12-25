include!("../common.rs");
include!("../path_safety.rs");
include!("../traceback.rs");

fn jsonschema_present() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "import jsonschema"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn abort_jsonschema() -> ! {
    let message = "jsonschema is required; install it with `python3 -m pip install -r requirements.txt`";
    if matches!(env::var("KUBRICK_DIAGNOSTICS").unwrap_or_default().to_lowercase().as_str(), "json" | "1" | "true") {
        let diag = Value::Map(vec![
            ("schema_version".into(), Value::Str("1.0.0".into())),
            ("status".into(), Value::Str("DEPENDENCY_UNAVAILABLE".into())),
            ("code".into(), Value::Str("DEPENDENCY_MISSING".into())),
            ("exit_code".into(), Value::Int(4)),
            ("message".into(), Value::Str(message.into())),
            ("reason_vector".into(), Value::List(vec![Value::Str("DEPENDENCY_MISSING".into())])),
            ("context".into(), Value::Map(vec![
                ("package".into(), Value::Str("jsonschema".into())),
                ("module".into(), Value::Str("jsonschema".into())),
                ("install".into(), Value::Str("python3 -m pip install -r requirements.txt".into())),
            ])),
            ("recoverable".into(), Value::Bool(true)),
        ]);
        eprintln!("{}", dumps_sorted_compact(&diag));
    } else {
        eprintln!("{message}");
    }
    std::process::exit(4);
}

fn known_frame_keys() -> &'static [&'static str] {
    &[
        "join","opens_with","prop_states","characters","wardrobe","apply_techniques","action",
        "reference_images","cast","start_frame","counts","shot_id","screen_side","axis_change",
        "light_states","object_states","keep","camera","cut","framing","end_framing","continuity","location_ref",
        "frame_id","ordinal","node_states","motif_ownership","material_states","residue","residue_add",
        "convergence_sites","required_mutations","prohibited_resets","allow_resets","duration_seconds",
        "durationSeconds","duration","title","scene","sound","audio_sound","speech_lines","dialogue",
        "lines","speech","negative_constraints","prompt","state_constraints","continuity_from_previous",
        "provider_parameters","qualityPreset","quality_preset","aspect_ratio","aspectRatio",
        "board_measurements","board_evidence","ask","video_prompt","videoPrompt",
    ]
}

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(v) = frame.get(key) {
        if v != &Value::Null {
            return Some(v);
        }
    }
    frame.get("provider_parameters").and_then(|p| p.get(key)).filter(|v| *v != &Value::Null)
}

fn frame_id(frame: &Value, index: usize) -> String {
    if let Some(Value::Str(s)) = frame.get("frame_id") {
        if !s.trim().is_empty() {
            return s.trim().to_string();
        }
    }
    format!("frame-{index:03}")
}

fn has_direction(frame: &Value) -> bool {
    frame_field(frame, "camera").is_some() || frame_field(frame, "cut").is_some()
}

fn unknown_rows(frame: &Value, shot: &str) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(map) = frame.as_map() {
        for (key, _) in map {
            if !known_frame_keys().contains(&key.as_str()) {
                found.push(format!("UNKNOWN_FIELD: unknown frame field '{key}' was not copied"));
            }
        }
    }
    if let Some(camera) = frame_field(frame, "camera") {
        if camera.as_map().is_none() {
            found.push("UNKNOWN_FIELD: camera must be an object".into());
        } else if let Some(map) = camera.as_map() {
            for (key, _) in map {
                if !["size", "angle", "lens_mm", "move", "focus"].contains(&key.as_str()) {
                    found.push(format!("UNKNOWN_FIELD: unknown camera field '{key}' was not copied"));
                }
            }
        }
    }
    let _ = shot;
    found
}

fn optional_frame_fields(spec: &Value) -> Vec<(String, Value)> {
    let mut extra = Vec::new();
    for key in ["duration_seconds", "title", "scene", "sound", "speech_lines"] {
        let Some(value) = spec.get(key) else { continue };
        if matches!(value, Value::Null) || matches!(value, Value::Str(s) if s.is_empty()) {
            continue;
        }
        if key == "speech_lines" {
            if let Value::Str(s) = value {
                if !s.trim().is_empty() {
                    extra.push((key.into(), Value::List(vec![Value::Str(s.trim().into())])));
                    continue;
                }
            }
        }
        extra.push((key.into(), value.clone()));
    }
    extra
}

fn text_value(value: &Value) -> Option<Value> {
    match value {
        Value::Str(s) => {
            let t = s.trim();
            if t.is_empty() { None } else { Some(Value::Str(t.to_string())) }
        }
        Value::List(items) => {
            let mut out = Vec::new();
            for item in items {
                match item {
                    Value::Str(s) if !s.trim().is_empty() => out.push(Value::Str(s.trim().to_string())),
                    _ => return None,
                }
            }
            if out.is_empty() || out.len() != items.len() { None } else { Some(Value::List(out)) }
        }
        _ => None,
    }
}

fn lens_number(value: &Value) -> Option<Value> {
    let parsed = match value {
        Value::Bool(_) => return None,
        Value::Int(n) => *n as f64,
        Value::Float(n) => *n,
        Value::Str(s) => s.parse().ok()?,
        _ => return None,
    };
    if parsed <= 0.0 { return None; }
    if parsed == (parsed as i64) as f64 { Some(Value::Int(parsed as i64)) } else { Some(Value::Float(parsed)) }
}

fn carried_camera(value: Option<&Value>) -> Option<Value> {
    let camera = value?;
    camera.as_map()?;
    let mut kept = Vec::new();
    for key in ["size", "angle", "move", "focus"] {
        if let Some(v) = camera.get(key) {
            if v != &Value::Null {
                if let Some(text) = text_value(v) {
                    kept.push((key.to_string(), text));
                }
            }
        }
    }
    if let Some(v) = camera.get("lens_mm") {
        if v != &Value::Null {
            if let Some(n) = lens_number(v) {
                kept.push(("lens_mm".into(), n));
            }
        }
    }
    if kept.is_empty() { None } else { Some(Value::Map(kept)) }
}

fn planning_frame_fields(spec: &Value) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    for key in [
        "join","opens_with","prop_states","characters","wardrobe","apply_techniques","action",
        "reference_images","cast","start_frame","counts","shot_id","screen_side","axis_change",
        "light_states","object_states","keep","cut","framing","end_framing","continuity","location_ref",
    ] {
        if let Some(v) = spec.get(key) {
            if v != &Value::Null {
                found.push((key.to_string(), v.clone()));
            }
        }
    }
    if let Some(camera) = carried_camera(spec.get("camera")) {
        found.push(("camera".into(), camera));
    }
    found
}

fn planning_root_fields(plan: &Value) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    for key in [
        "props","characters","short_beat_threshold_seconds","location","counts","locks","keep","delivery",
        "audio_strategy","budget_cap_credits","model","input_mode","as_of","drift_max_age_days","capability_max_age_days",
    ] {
        if let Some(v) = plan.get(key) {
            if v != &Value::Null {
                found.push((key.to_string(), v.clone()));
            }
        }
    }
    found
}

fn normalized_lock(text: &str) -> String {
    text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn introduces(added: &str, pending: &str) -> bool {
    let left = normalized_lock(added);
    let right = normalized_lock(pending);
    !left.is_empty() && !right.is_empty() && (right.contains(&left) || left.contains(&right))
}

fn introduced_residue(prior: &[String], added: &[Value], pending: &[String]) -> (Vec<String>, Vec<String>) {
    let fresh: Vec<String> = added.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let mut kept = Vec::new();
    let mut still = Vec::new();
    for item in pending {
        let text = item.trim().to_string();
        if text.is_empty() { continue; }
        if fresh.iter().any(|piece| introduces(piece, &text)) {
            kept.push(text);
        } else {
            still.push(text);
        }
    }
    let mut out = Vec::new();
    for item in prior.iter().chain(fresh.iter()).chain(kept.iter()) {
        if !out.contains(item) {
            out.push(item.clone());
        }
    }
    (out, still)
}

fn norm_term(text: &str) -> String {
    let cleaned = text.to_lowercase().replace('_', " ").replace('-', " ").replace('\'', "").replace('\u{2019}', "");
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn negated(text: &str) -> bool {
    let norm = format!(" {} ", norm_term(text));
    [" no ", " not ", " non ", " never ", " without ", " avoid ", " dont "].iter().any(|w| norm.contains(w))
}

fn grammar_entries() -> Vec<Value> {
    let path = skill_root().join("assets/grammar/film_grammar.yaml");
    let loaded = load_mapping_file(&path.display().to_string()).unwrap_or(Value::Map(vec![]));
    match loaded.get("entries") {
        Some(Value::List(items)) => items.clone(),
        _ => vec![],
    }
}

fn alias_names(entry: &Value) -> Vec<String> {
    let mut names = vec![entry.get_str("id")];
    if let Some(Value::List(items)) = entry.get("aliases") {
        for item in items {
            names.push(py_str(item));
        }
    }
    names.into_iter().filter(|n| !n.trim().is_empty()).collect()
}

fn match_term(text: &str, category: &str, entries: &[Value], field: &str) -> Option<Value> {
    let norm = norm_term(text);
    if negated(text) {
        return None;
    }
    let part = if field == "focus" { "focus" } else { "" };
    for entry in entries {
        if entry.get_str("category") != category {
            continue;
        }
        if !part.is_empty() && !entry.get_str("id").contains(part) {
            continue;
        }
        if alias_names(entry).iter().any(|name| norm_term(name) == norm) {
            return Some(entry.clone());
        }
    }
    let mut best: Option<Value> = None;
    let mut best_len = 0;
    let padded = format!(" {norm} ");
    for entry in entries {
        if entry.get_str("category") != category {
            continue;
        }
        if !part.is_empty() && !entry.get_str("id").contains(part) {
            continue;
        }
        for name in alias_names(entry) {
            let alias = norm_term(&name);
            if alias.is_empty() || alias.len() <= best_len {
                continue;
            }
            if padded.contains(&format!(" {alias} ")) {
                best = Some(entry.clone());
                best_len = alias.len();
            }
        }
    }
    best
}

fn split_terms(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Str(s) => {
            let text = s.trim();
            if text.is_empty() {
                return Some(vec![]);
            }
            let mut parts = Vec::new();
            let mut cur = String::new();
            let chars: Vec<char> = text.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let rest: String = chars[i..].iter().collect();
                if rest.starts_with(" and ") || chars[i] == ',' || chars[i] == ';' || chars[i] == '+' {
                    if !cur.trim().is_empty() {
                        parts.push(cur.trim().to_string());
                    }
                    cur.clear();
                    if rest.starts_with(" and ") {
                        i += 5;
                    } else {
                        i += 1;
                    }
                    continue;
                }
                cur.push(chars[i]);
                i += 1;
            }
            if !cur.trim().is_empty() {
                parts.push(cur.trim().to_string());
            }
            Some(parts)
        }
        Value::List(items) => {
            let mut parts = Vec::new();
            for item in items {
                let Value::Str(s) = item else { return None };
                if !s.trim().is_empty() {
                    parts.push(s.trim().to_string());
                }
            }
            Some(parts)
        }
        _ => None,
    }
}

fn term_warning(field: &str, value: &str) -> String {
    let prefix = if negated(value) { "unknown negated " } else { "unknown " };
    format!("UNKNOWN_GRAMMAR_TERM: {prefix}{field} term '{value}'")
}

fn lens_warnings(value: &Value, entries: &[Value]) -> Vec<String> {
    let Some(number) = lens_number(value) else {
        return vec![format!("UNKNOWN_GRAMMAR_TERM: lens_mm {} is not a focal length", py_repr_local(value))];
    };
    let millimetres = match number {
        Value::Int(n) => n as f64,
        Value::Float(n) => n,
        _ => return vec![],
    };
    let shown = if millimetres.fract() == 0.0 { format!("{}", millimetres as i64) } else { format!("{millimetres}") };
    let mut bands = 0;
    for entry in entries {
        if entry.get_str("category") != "lens_band" {
            continue;
        }
        let low = match entry.get("lens_mm_min") {
            Some(Value::Int(n)) => *n as f64,
            Some(Value::Float(n)) => *n,
            _ => continue,
        };
        let high = match entry.get("lens_mm_max") {
            Some(Value::Int(n)) => *n as f64,
            Some(Value::Float(n)) => *n,
            None | Some(Value::Null) => f64::INFINITY,
            _ => continue,
        };
        if low <= millimetres && millimetres <= high {
            bands += 1;
        }
    }
    if bands == 1 {
        vec![]
    } else {
        vec![format!("LENS_BAND_UNMAPPED: lens {shown} mm does not fall in a known lens band")]
    }
}

fn py_repr_local(value: &Value) -> String {
    match value {
        Value::Str(s) => format!("'{s}'"),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => py_str(other),
    }
}

fn grammar_warnings(frame: &Value, shot: &str, entries: &[Value]) -> Vec<String> {
    let mut warns = Vec::new();
    if let Some(camera) = frame_field(frame, "camera") {
        if let Some(map) = camera.as_map() {
            let mut move_entries = Vec::new();
            for (field, category) in [("size", "shot_size"), ("angle", "angle"), ("move", "move"), ("focus", "move")] {
                if let Some(value) = camera.get(field) {
                    if value == &Value::Null {
                        continue;
                    }
                    match split_terms(value) {
                        None => warns.push(term_warning(field, &py_str(value))),
                        Some(parts) => {
                            for part in parts {
                                match match_term(&part, category, entries, field) {
                                    Some(entry) => {
                                        if field == "move" {
                                            move_entries.push(entry);
                                        }
                                    }
                                    None => warns.push(term_warning(field, part.trim())),
                                }
                            }
                        }
                    }
                }
            }
            if let Some(lens) = camera.get("lens_mm") {
                if lens != &Value::Null {
                    warns.extend(lens_warnings(lens, entries));
                }
            }
            let primary: Vec<String> = move_entries.iter().map(|e| e.get_str("id")).filter(|id| id != "handheld" && id != "stabilised-float").collect();
            if primary.len() > 1 {
                warns.push(format!("MOVE_CHAIN_CONFLICT: {} on {shot} names more than one primary camera move", primary.join(", ")));
            } else if chains(frame) {
                let mut names = Vec::new();
                for entry in &move_entries {
                    if let Some(Value::List(items)) = entry.get("conflicts") {
                        if items.iter().any(|item| py_str(item) == "chain_from_start_frame") {
                            let id = entry.get_str("id");
                            let id = if id.is_empty() { "move".into() } else { id };
                            if !names.contains(&id) {
                                names.push(id);
                            }
                        }
                    }
                }
                if !names.is_empty() {
                    warns.push(format!("MOVE_CHAIN_CONFLICT: {} on {shot} chains from a start frame; a snap or whip cannot ride that chain", names.join(", ")));
                }
            }
            let _ = map;
        }
    }
    if let Some(cut) = frame_field(frame, "cut") {
        match split_terms(cut) {
            None => warns.push(term_warning("cut", &py_str(cut))),
            Some(parts) => {
                for part in parts {
                    if match_term(&part, "edit", entries, "cut").is_none() {
                        warns.push(term_warning("cut", part.trim()));
                    }
                }
            }
        }
    }
    warns
}

fn chains(frame: &Value) -> bool {
    match frame_field(frame, "join") {
        Some(join) => join.get("chain_from").and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false),
        None => false,
    }
}

fn map_get_obj(value: Option<&Value>) -> Value {
    match value {
        Some(v) if v.as_map().is_some() => v.clone(),
        _ => Value::Map(vec![]),
    }
}

fn propagate(graph: &Value, plan: &Value) -> Value {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut frames_out = Vec::new();
    let mut nodes: Vec<(String, Value)> = Vec::new();
    if let Some(Value::List(items)) = graph.get("nodes") {
        for node in items {
            let id = node.get_str("id");
            if !id.is_empty() {
                nodes.push((id, node.clone()));
            }
        }
    }
    if graph.get("validation").and_then(|v| v.get("status")).and_then(|v| v.as_str()) != Some("VALID") {
        errors.push("source graph is not VALID".to_string());
    }
    let mut prior_states: Vec<(String, Value)> = nodes.iter().map(|(id, node)| {
        (id.clone(), node.get("initial_state").cloned().unwrap_or(Value::Str("present".into())))
    }).collect();
    let mut prior_owners: Vec<(String, Value)> = nodes.iter().map(|(id, _)| (id.clone(), Value::Null)).collect();
    let mut pending: Vec<String> = match graph.get("residue") {
        Some(Value::List(items)) => items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    };
    let mut prior_residue: Vec<String> = Vec::new();
    let plan_frames = match plan.get("frames") {
        Some(Value::List(items)) => items.clone(),
        _ => vec![],
    };
    let needs_grammar = plan_frames.iter().any(has_direction);
    if needs_grammar && !jsonschema_present() {
        abort_jsonschema();
    }
    let grammar = if needs_grammar { grammar_entries() } else { vec![] };
    for (offset, spec) in plan_frames.iter().enumerate() {
        let ordinal = offset + 1;
        let mut states = prior_states.clone();
        if let Some(Value::Map(updates)) = spec.get("node_states") {
            for (k, v) in updates {
                map_set(&mut states, k, v.clone());
            }
        }
        let mut owners = prior_owners.clone();
        if let Some(Value::Map(updates)) = spec.get("motif_ownership") {
            for (k, v) in updates {
                map_set(&mut owners, k, v.clone());
            }
        }
        let added = match spec.get("residue_add") {
            Some(Value::List(items)) => items.clone(),
            _ => vec![],
        };
        let (residue, still) = introduced_residue(&prior_residue, &added, &pending);
        pending = still;
        let mut resets = Vec::new();
        for (node_id, value) in &states {
            let initial = nodes.iter().find(|(id, _)| id == node_id).and_then(|(_, node)| node.get("initial_state")).cloned().unwrap_or(Value::Null);
            let changed = prior_states.iter().any(|(id, old)| id == node_id && old != value);
            if changed && value == &initial {
                resets.push(format!("{node_id}:reset-to-initial"));
            }
        }
        let evidenced = dumps_sorted(spec);
        if let Some(Value::List(items)) = spec.get("required_mutations") {
            for item in items {
                let text = py_str(item);
                if !evidenced.contains(&text) {
                    warnings.push(format!("frame {ordinal} required mutation not evidenced: {text}"));
                }
            }
        }
        let sites = match graph.get("convergence_sites") {
            Some(Value::List(items)) => Value::List(items.iter().map(|site| site.get("site_id").cloned().unwrap_or(Value::Null)).collect()),
            _ => Value::List(vec![]),
        };
        let frame_id_v = spec.get("frame_id").cloned().unwrap_or(Value::Str(format!("frame-{ordinal:03}")));
        let mut frame = vec![
            ("frame_id".into(), frame_id_v),
            ("ordinal".into(), Value::Int(ordinal as i64)),
            ("node_states".into(), Value::Map(states.clone())),
            ("motif_ownership".into(), Value::Map(owners.clone())),
            ("object_states".into(), map_get_obj(spec.get("object_states"))),
            ("light_states".into(), map_get_obj(spec.get("light_states"))),
            ("material_states".into(), map_get_obj(spec.get("material_states"))),
            ("residue".into(), Value::List(residue.iter().cloned().map(Value::Str).collect())),
            ("convergence_sites".into(), spec.get("convergence_sites").cloned().unwrap_or(sites)),
            ("required_mutations".into(), spec.get("required_mutations").cloned().unwrap_or(Value::List(vec![]))),
            ("prohibited_resets".into(), Value::List(resets.iter().cloned().map(Value::Str).collect())),
        ];
        for (k, v) in optional_frame_fields(spec) {
            map_set(&mut frame, &k, v);
        }
        for (k, v) in planning_frame_fields(spec) {
            map_set(&mut frame, &k, v);
        }
        frames_out.push(Value::Map(frame));
        if !resets.is_empty() && !matches!(spec.get("allow_resets"), Some(Value::Bool(true))) {
            for item in &resets {
                errors.push(format!("frame {ordinal} prohibited reset: {item}"));
            }
        }
        prior_states = states;
        prior_owners = owners;
        prior_residue = residue;
        let shot = frame_id(spec, ordinal);
        warnings.extend(unknown_rows(spec, &shot));
        if has_direction(spec) {
            warnings.extend(grammar_warnings(spec, &shot, &grammar));
        }
    }
    if frames_out.len() < 2 {
        errors.push("at least two frames are required".into());
    }
    let status = if errors.is_empty() { "VALID" } else { "INVALID" };
    let mut result = vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("storyboard_id".into(), Value::Str({
            let id = plan.get_str("storyboard_id");
            if id.is_empty() { "kubrick-storyboard".into() } else { id }
        })),
        ("graph_id".into(), Value::Str({
            let id = graph.get_str("graph_id");
            if id.is_empty() { "unknown".into() } else { id }
        })),
        ("frames".into(), Value::List(frames_out.clone())),
        ("validation".into(), Value::Map(vec![
            ("status".into(), Value::Str(status.into())),
            ("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())),
            ("warnings".into(), Value::List(warnings.into_iter().map(Value::Str).collect())),
            ("frame_count".into(), Value::Int(frames_out.len() as i64)),
        ])),
    ];
    for (k, v) in planning_root_fields(plan) {
        map_set(&mut result, &k, v);
    }
    Value::Map(result)
}

fn source_line(path: &Path, number: usize) -> String {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| text.lines().nth(number - 1).map(|s| s.to_string()))
        .unwrap_or_default()
}

fn runpy_lines() -> (usize, usize) {
    let output = std::process::Command::new("python3")
        .args(["-c", "import sysconfig; print(sysconfig.get_path('stdlib'))"])
        .output();
    let stdlib = output.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let text = fs::read_to_string(Path::new(&stdlib).join("runpy.py")).unwrap_or_default();
    let mut run_module = 229;
    let mut run_code = 88;
    let mut in_run_module = false;
    let mut in_run_code = false;
    for (idx, line) in text.lines().enumerate() {
        let n = idx + 1;
        if line.starts_with("def run_module(") {
            in_run_module = true;
            in_run_code = false;
        } else if line.starts_with("def _run_code(") {
            in_run_code = true;
            in_run_module = false;
        } else if line.starts_with("def ") {
            in_run_module = false;
            in_run_code = false;
        }
        if in_run_module && line.contains("return _run_code(") {
            run_module = n;
        }
        if in_run_code && line.contains("exec(code, run_globals)") {
            run_code = n;
        }
    }
    (run_module, run_code)
}

fn pathlib_frames(missing: &str) -> String {
    let probe = format!(
        "import traceback\nfrom pathlib import Path\ntry:\n    Path({missing:?}).read_text(encoding='utf-8')\nexcept Exception:\n    text = traceback.format_exc()\n    lines = text.splitlines()\n    start = next(i for i, line in enumerate(lines) if 'pathlib' in line and line.startswith('  File '))\n    print('\\n'.join(lines[start:]), end='')\n"
    );
    let output = std::process::Command::new("python3").args(["-c", &probe]).output();
    output.ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

fn underline_for(line: &str, missing: &str) -> String {
    let probe_path = format!("/tmp/kubrick-underline-{}.py", std::process::id());
    let indented = if line.starts_with(' ') || line.starts_with('\t') {
        line.to_string()
    } else {
        format!("    {line}")
    };
    let body = format!(
        "import traceback\nfrom pathlib import Path\nfile_path = Path({missing:?})\ndef load(p):\n    return Path(p).read_text(encoding='utf-8')\ntry:\n{indented}\nexcept Exception:\n    print(traceback.format_exc(), end='')\n"
    );
    let _ = fs::write(&probe_path, body);
    let out = std::process::Command::new("python3").arg(&probe_path).output();
    let _ = fs::remove_file(&probe_path);
    let text = out.ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let needle = line.trim();
    let mut lines = text.lines();
    while let Some(cur) = lines.next() {
        if cur.trim() == needle {
            let next = lines.next().unwrap_or("");
            let mark = next.trim();
            if !mark.is_empty() && mark.chars().all(|c| c == '^' || c == '~') {
                return next.to_string();
            }
        }
    }
    String::new()
}

fn emit_missing(path: &str, graph: bool) -> ! {
    let root = skill_root();
    let script = root.join("scripts/propagate_graph_state.py");
    let module = root.join("src/kubrick/plan/propagate_graph_state.py");
    let loader = root.join("src/kubrick/runtime/structured_io.py");
    let (run_module, run_code) = tb_runpy_lines();
    let script_line = tb_source_line(&script, 17);
    let module_line = tb_source_line(&module, 139);
    let main_line = tb_source_line(&module, 130);
    let loader_line = tb_source_line(&loader, 15);
    let present = std::env::temp_dir().join(format!("kubrick-present-{}", std::process::id()));
    let _ = fs::write(&present, "graph_id: present\n");
    let graph_path = if graph { path.to_string() } else { present.display().to_string() };
    let plan_path = if graph { present.display().to_string() } else { path.to_string() };
    let probe = format!(
        "import traceback\nfrom pathlib import Path\nclass runpy:\n    @staticmethod\n    def run_module(*a, **k):\n        main()\nargs = type('A', (), {{'graph': {graph_path:?}, 'plan': {plan_path:?}}})()\ndef load(path):\n    file_path = Path(path)\n    {}\n    return file_path\ndef propagate(a, b):\n    return (a, b)\ndef main():\n    {}\ntry:\n    {}\nexcept Exception:\n    print(traceback.format_exc(), end='')\n",
        loader_line.trim(),
        main_line.trim(),
        script_line.trim(),
    );
    let probe_text = tb_probe(&probe);
    let run_mark = tb_underline_after(&probe_text, script_line.trim());
    let main_call_mark = tb_underline_after(&probe_text, module_line.trim());
    let load_mark = tb_underline_after(&probe_text, main_line.trim());
    let read_mark = tb_underline_after(&probe_text, loader_line.trim());
    eprint!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    {}\n{}  File \"<frozen runpy>\", line {run_module}, in run_module\n  File \"<frozen runpy>\", line {run_code}, in _run_code\n  File \"{}\", line 139, in <module>\n    {}\n{}  File \"{}\", line 130, in main\n    {}\n{}  File \"{}\", line 15, in load_mapping\n    {}\n{}{}\n",
        script.display(),
        script_line.trim_start(),
        tb_with_mark(&run_mark),
        module.display(),
        module_line.trim_start(),
        tb_with_mark(&main_call_mark),
        module.display(),
        main_line.trim_start(),
        tb_with_mark(&load_mark),
        loader.display(),
        loader_line.trim_start(),
        tb_with_mark(&read_mark),
        tb_pathlib_frames(path),
    );
    std::process::exit(1);
}

fn print_help() {
    println!("usage: propagate_graph_state.py [-h] --graph GRAPH --plan PLAN");
    println!("                                [--output OUTPUT]");
    println!();
    println!("options:");
    println!("  -h, --help       show this help message and exit");
    println!("  --graph GRAPH");
    println!("  --plan PLAN");
    println!("  --output OUTPUT");
}

fn main() {
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        print_help();
        return;
    }
    let graph = flag_value(&args, "--graph");
    let plan = flag_value(&args, "--plan");
    if graph.is_none() || plan.is_none() {
        eprintln!("usage: propagate_graph_state.py [-h] --graph GRAPH --plan PLAN");
        eprintln!("                                [--output OUTPUT]");
        eprintln!("propagate_graph_state.py: error: the following arguments are required: --graph, --plan");
        std::process::exit(2);
    }
    let graph_path = graph.unwrap();
    let plan_path = plan.unwrap();
    if !Path::new(&graph_path).is_file() {
        emit_missing(&graph_path, true);
    }
    if !Path::new(&plan_path).is_file() {
        emit_missing(&plan_path, false);
    }
    let graph_v = load_mapping_file(&graph_path).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let plan_v = load_mapping_file(&plan_path).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let result = propagate(&graph_v, &plan_v);
    let text = yaml_safe_dump(&result);
    if let Some(output) = flag_value(&args, "--output") {
        if let Err(err) = write_text_bounded(&output, &text, None) {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    } else {
        println!("{text}");
    }
    let valid = result.get("validation").and_then(|v| v.get("status")).and_then(|v| v.as_str()) == Some("VALID");
    std::process::exit(if valid { 0 } else { 1 });
}
