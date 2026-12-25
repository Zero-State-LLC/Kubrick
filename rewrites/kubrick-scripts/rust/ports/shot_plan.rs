include!("../common.rs");
include!("../schema.rs");

fn module_present(name: &str) -> bool {
    std::process::Command::new("python3")
        .args(["-c", &format!("import {name}")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn require_module(module: &str, package: &str) {
    if module_present(module) { return; }
    eprintln!("{package} is required; install it with `python3 -m pip install -r requirements.txt`");
    std::process::exit(4);
}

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
        .unwrap_or_else(|_| { eprintln!("shot_plan could not run {name}"); std::process::exit(1); });
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        let _ = io::stdout().write_all(&output.stdout);
        std::process::exit(output.status.code().unwrap_or(1));
    }
    parse_json(String::from_utf8_lossy(&output.stdout).trim()).unwrap_or(Value::Null)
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

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(value) = frame.get(key) {
        if !matches!(value, Value::Null) { return Some(value); }
    }
    frame.get("provider_parameters").and_then(|p| p.get(key)).filter(|v| !matches!(v, Value::Null))
}

fn frame_id(frame: &Value, index: usize) -> String {
    match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => format!("frame-{index:03}"),
    }
}

fn chain_source(frame: &Value) -> Option<String> {
    let raw = frame_field(frame, "join")?;
    let source = raw.get("chain_from")?;
    match source {
        Value::Str(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn planned_duration(frame: &Value, default: f64) -> f64 {
    for key in ["duration_seconds", "durationSeconds", "duration"] {
        if let Some(parsed) = as_float(frame_field(frame, key)) {
            return parsed;
        }
    }
    default
}

fn text_items(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Some(Value::List(items)) => items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}

fn warning_row(code: &str, shot: Option<&str>, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), shot.map(|s| Value::Str(s.into())).unwrap_or(Value::Null)),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn py_round4(value: f64) -> f64 {
    let scaled = value * 10000.0;
    let floor = scaled.floor();
    let frac = scaled - floor;
    let rounded = if (frac - 0.5).abs() < 1e-9 {
        if (floor as i64) % 2 == 0 { floor } else { floor + 1.0 }
    } else if frac > 0.5 {
        floor + 1.0
    } else {
        floor
    };
    rounded / 10000.0
}

fn seconds_text(value: f64) -> String {
    let rounded = py_round4(value);
    if rounded.fract() == 0.0 { format!("{}", rounded as i64) } else { format_float(rounded) }
}

fn capabilities(provider: &str, document: Option<&Value>) -> Value {
    let mut payload = vec![("provider".into(), Value::Str(provider.into()))];
    if let Some(document) = document {
        payload.push(("document".into(), document.clone()));
    }
    call_port("provider_capabilities", "capabilities_for_document", &Value::Map(payload))
}

fn duration_warnings(frames: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        if ["duration_seconds", "durationSeconds", "duration"].iter().any(|key| as_float(frame_field(frame, key)).is_some()) {
            continue;
        }
        let shot = frame_id(frame, offset + 1);
        let text = format!("shot {shot} has no duration; using {}s", format_float(planned_duration(frame, 8.0)));
        found.push(warning_row("DURATION_MISSING", Some(&shot), &text, "set duration_seconds on the frame"));
    }
    found
}

fn num_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.is_finite() { Value::Int(n as i64) } else { Value::Float(n) }
}

fn short_beat_warnings(frames: &[Value], provider: &str, document: Option<&Value>, default_duration: f64) -> Vec<Value> {
    let caps = capabilities(provider, document);
    if !matches!(caps.get("is_multi_shot_single_clip"), Some(Value::Bool(true))) || frames.len() < 2 {
        return vec![];
    }
    let limit = as_float(Some(&call_port("provider_limits", "short_beat_threshold", &Value::Map(vec![
        ("caps".into(), caps.clone()),
        ("document".into(), document.cloned().unwrap_or(Value::Null)),
    ])))).unwrap_or(2.0);
    let minimum = as_float(caps.get("min_duration_seconds"));
    let floor = minimum.map(seconds_text).unwrap_or_else(|| "the provider minimum".into());
    let mut found = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let duration = planned_duration(frame, default_duration);
        if duration > limit { continue; }
        let shot = frame_id(frame, offset + 1);
        let shown = seconds_text(duration);
        found.push(warning_row(
            "SHORT_BEAT",
            Some(&shot),
            &format!("shot {shot} is {shown}s, at or below the {}s short-beat threshold; a multi-shot single clip absorbs a beat this short", seconds_text(limit)),
            &format!("generate {shot} as its own separate clip at the provider minimum of {floor}s, then trim"),
        ));
    }
    found
}

fn validate_joins(frames: &[Value]) -> Vec<String> {
    let ids: Vec<String> = frames.iter().enumerate().map(|(i, f)| frame_id(f, i + 1)).collect();
    let mut errors = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        let shot = &ids[index];
        let Some(raw) = frame_field(frame, "join") else { continue };
        if matches!(raw, Value::Str(s) if s == "cut") { continue; }
        if raw.as_map().is_none() || raw.get("chain_from").is_none() {
            errors.push(format!("shot {shot} join must be cut or chain_from"));
            continue;
        }
        if let Some(at) = raw.get("at_seconds") {
            if !matches!(at, Value::Null) && as_float(Some(at)).is_none() {
                errors.push(format!("shot {shot} at_seconds is not a number"));
                continue;
            }
        }
        let Some(source) = chain_source(frame) else {
            errors.push(format!("shot {shot} chain_from is missing"));
            continue;
        };
        let Some(pos) = ids.iter().position(|id| id == &source) else {
            errors.push(format!("shot {shot} chain_from {source} is an unknown frame"));
            continue;
        };
        if source == *shot {
            errors.push(format!("shot {shot} chain_from names the same frame"));
        } else if pos > index {
            errors.push(format!("shot {shot} chain_from {source} names a later frame"));
        }
    }
    errors
}

fn opens_with_exit(frame: &Value) -> bool {
    if let Some(Value::Str(declared)) = frame_field(frame, "opens_with") {
        let folded = declared.trim().to_lowercase();
        if ["exit", "exits", "walks out", "leaves frame"].contains(&folded.as_str()) {
            return true;
        }
    }
    let mut leading = String::new();
    for key in ["action", "prompt"] {
        if let Some(Value::Str(value)) = frame_field(frame, key) {
            if !value.trim().is_empty() {
                leading = value.split(';').next().unwrap_or("").to_string();
                break;
            }
        }
    }
    let folded = leading.to_lowercase();
    if folded.split(|c: char| !c.is_alphanumeric()).any(|w| w == "exits") { return true; }
    ["walks out", "walk out", "leaves frame", "leave frame"].iter().any(|p| folded.contains(p))
}

fn positive_bound(provider: &str, key: &str, document: Option<&Value>) -> f64 {
    let parsed = as_float(capabilities(provider, document).get(key));
    match parsed {
        Some(v) if v > 0.0 => v,
        _ => 0.0,
    }
}

fn generation_seconds(planned: f64, chained: bool, exit_open: bool, provider: &str, document: Option<&Value>) -> (f64, f64) {
    let hold = if chained && !exit_open { positive_bound(provider, "start_frame_hold_seconds", document) } else { 0.0 };
    let floor = positive_bound(provider, "min_duration_seconds", document);
    let mut generated = py_round4((planned + hold).max(floor));
    if matches!(capabilities(provider, document).get("duration_integer"), Some(Value::Bool(true))) {
        generated = (generated - 1e-9).ceil();
    }
    (generated, hold)
}

fn padding_errors(frames: &[Value], provider: &str, default_duration: f64, document: Option<&Value>) -> Vec<String> {
    let mut errors = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let planned = planned_duration(frame, default_duration);
        let (generated, hold) = generation_seconds(planned, chain_source(frame).is_some(), opens_with_exit(frame), provider, document);
        if hold <= 0.0 { continue; }
        let maximum = as_float(capabilities(provider, document).get("max_duration_seconds"));
        if let Some(maximum) = maximum {
            if maximum > 0.0 && generated > maximum {
                let shot = frame_id(frame, offset + 1);
                errors.push(format!(
                    "shot {shot} padded duration {}s exceeds {provider} maximum {}s; refusing to clamp or drop the shot",
                    seconds_text(generated), seconds_text(maximum)
                ));
            }
        }
    }
    errors
}

fn load_techniques() -> Value {
    require_module("yaml", "PyYAML");
    require_module("jsonschema", "jsonschema");
    let root = skill_root();
    let path = root.join("assets/techniques/techniques.yaml");
    let loaded = parse_yaml(&fs::read_to_string(&path).unwrap_or_default()).unwrap_or(Value::Null);
    if loaded.as_map().is_none() {
        eprintln!("technique library must be an object");
        std::process::exit(1);
    }
    let schema_path = root.join("schemas/techniques.schema.json");
    let schema = parse_json(&fs::read_to_string(&schema_path).unwrap_or_default()).unwrap_or(Value::Null);
    if let Some(err) = iter_errors(&loaded, &schema, &schema_path).first() {
        eprintln!("{}", err.message);
        std::process::exit(1);
    }
    loaded
}

fn match_techniques(frames: &[Value], provider: &str, document: Option<&Value>) -> Vec<Value> {
    let mut found = Vec::new();
    if frames.is_empty() { return found; }
    let library = load_techniques();
    let techniques = match library.get("techniques") {
        Some(Value::List(items)) => items.clone(),
        _ => vec![],
    };
    for (offset, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, offset + 1);
        let opted = text_items(frame_field(frame, "apply_techniques"));
        for technique in &techniques {
            if technique.as_map().is_none() { continue; }
            let matched = matches!(call_port("plan_cues", "technique_matches", &Value::Map(vec![
                ("technique".into(), technique.clone()),
                ("frame".into(), frame.clone()),
                ("frames".into(), Value::List(frames.to_vec())),
                ("provider".into(), Value::Str(provider.into())),
                ("document".into(), document.cloned().unwrap_or(Value::Null)),
                ("index".into(), Value::Int(offset as i64)),
            ])), Value::Bool(true));
            if !matched { continue; }
            let tech_id = technique.get("id").map(py_str).unwrap_or_default();
            found.push(Value::Map(vec![
                ("id".into(), Value::Str(tech_id.clone())),
                ("shot".into(), Value::Str(shot.clone())),
                ("intent".into(), Value::Str(technique.get("intent").map(py_str).unwrap_or_default())),
                ("prompt_template".into(), Value::Str(technique.get("prompt_template").map(py_str).unwrap_or_default())),
                ("trim_guidance".into(), Value::Str(technique.get("trim_guidance").map(py_str).unwrap_or_default())),
                ("evidence".into(), Value::Str(technique.get("evidence").map(py_str).unwrap_or_default())),
                ("applied".into(), Value::Bool(opted.iter().any(|id| id == &tech_id))),
            ]));
        }
    }
    found
}

fn opted_clauses(suggestions: &[Value], shot: &str, wanted: &[String]) -> Vec<String> {
    let mut clauses = Vec::new();
    for item in suggestions {
        let template = item.get("prompt_template").map(py_str).unwrap_or_default().trim().to_string();
        let same = item.get("shot").map(py_str).unwrap_or_default() == shot && matches!(item.get("applied"), Some(Value::Bool(true)));
        let id = item.get("id").map(py_str).unwrap_or_default();
        if same && wanted.iter().any(|w| w == &id) && !template.is_empty() && !clauses.iter().any(|c| c == &template) {
            clauses.push(template);
        }
    }
    clauses
}

fn list_of(value: &Value) -> Vec<Value> {
    value.as_list().cloned().unwrap_or_default()
}

fn collect_prep(document: &Value, frames: &[Value], provider: &str, extra_locks: &[String], default_duration: f64) -> Value {
    let mut merged = document.clone();
    let mut locks = text_items(document.get("character_locks"));
    locks.extend(extra_locks.iter().filter(|s| !s.trim().is_empty()).cloned());
    if !locks.is_empty() {
        let mut unique = Vec::new();
        for lock in locks {
            if !unique.iter().any(|u| u == &lock) { unique.push(lock); }
        }
        if let Value::Map(map) = &mut merged {
            map_set(map, "character_locks", Value::List(unique.into_iter().map(Value::Str).collect()));
        }
    }
    let assigned = call_port("continuity_locks", "prop_assignments", &Value::Map(vec![
        ("document".into(), merged.clone()),
        ("frames".into(), Value::List(frames.to_vec())),
    ]));
    let prop_lines = assigned.as_list().and_then(|i| i.first()).cloned().unwrap_or(Value::Map(vec![]));
    let prop_errors = assigned.as_list().and_then(|i| i.get(1)).and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let techniques = match_techniques(frames, provider, Some(&merged));
    let mut lock_map = Vec::new();
    let mut opted = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, offset + 1);
        let props = prop_lines.get(&shot).and_then(|v| v.as_list()).cloned().unwrap_or_default();
        let lines = call_port("reference_lint", "prompt_lines", &Value::Map(vec![
            ("document".into(), merged.clone()),
            ("frame".into(), frame.clone()),
            ("prop_lines".into(), Value::List(props)),
        ]));
        lock_map.push((shot.clone(), lines));
        let wanted = text_items(frame_field(frame, "apply_techniques"));
        opted.push((shot.clone(), Value::List(opted_clauses(&techniques, &shot, &wanted).into_iter().map(Value::Str).collect())));
    }
    let audio = call_port("audio_screen_locks", "lint", &Value::Map(vec![
        ("document".into(), merged.clone()),
        ("frames".into(), Value::List(frames.to_vec())),
    ]));
    let audio_warnings = audio.as_list().and_then(|i| i.first()).and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let voice_errors = audio.as_list().and_then(|i| i.get(1)).and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let mut board_doc = merged.clone();
    if let Value::Map(map) = &mut board_doc {
        map_set(map, "frames", Value::List(frames.to_vec()));
    }
    let board = call_port("board_qc", "prep", &board_doc);
    let mut warnings = duration_warnings(frames);
    warnings.extend(short_beat_warnings(frames, provider, Some(&merged), default_duration));
    warnings.extend(list_of(&call_port("drift_registry", "registry_warnings", &Value::Map(vec![
        ("document".into(), merged.clone()),
        ("frames".into(), Value::List(frames.to_vec())),
        ("provider".into(), Value::Str(provider.into())),
    ]))));
    warnings.extend(list_of(&call_port("plan_cues", "keep_clear_warnings", &Value::Map(vec![
        ("document".into(), merged.clone()),
        ("frames".into(), Value::List(frames.to_vec())),
    ]))));
    warnings.extend(list_of(&call_port("continuity_locks", "reference_warnings", &Value::Map(vec![
        ("document".into(), merged.clone()),
    ]))));
    warnings.extend(list_of(&call_port("reference_lint", "extra_warnings", &Value::Map(vec![
        ("document".into(), merged.clone()),
        ("frames".into(), Value::List(frames.to_vec())),
        ("provider".into(), Value::Str(provider.into())),
    ]))));
    warnings.extend(audio_warnings);
    warnings.extend(list_of(&call_port("provider_capabilities", "capability_warnings", &Value::Map(vec![
        ("provider".into(), Value::Str(provider.into())),
        ("document".into(), merged.clone()),
    ]))));
    warnings.extend(list_of(&call_port("film_grammar", "frame_prep_warnings", &Value::Map(vec![
        ("frames".into(), Value::List(frames.to_vec())),
    ]))));
    warnings.extend(list_of(&board.get("warnings").cloned().unwrap_or(Value::List(vec![]))));
    warnings.extend(list_of(&call_port("framing", "framing_warnings", &Value::Map(vec![
        ("frames".into(), Value::List(frames.to_vec())),
    ]))));
    warnings.extend(list_of(&call_port("ref_pack", "pack_warnings", &Value::Map(vec![
        ("document".into(), merged.clone()),
        ("frames".into(), Value::List(frames.to_vec())),
    ]))));
    let high = call_port("spend_plan", "shot_count_warning", &Value::Map(vec![
        ("count".into(), Value::Int(frames.len() as i64)),
        ("provider".into(), Value::Str(provider.into())),
        ("document".into(), merged.clone()),
    ]));
    if !matches!(high, Value::Null) { warnings.push(high); }
    let mut errors: Vec<Value> = validate_joins(frames).into_iter().map(Value::Str).collect();
    errors.extend(prop_errors);
    errors.extend(voice_errors);
    errors.extend(list_of(&board.get("errors").cloned().unwrap_or(Value::List(vec![]))));
    Value::Map(vec![
        ("warnings".into(), Value::List(warnings)),
        ("errors".into(), Value::List(errors)),
        ("locks".into(), Value::Map(lock_map)),
        ("opted".into(), Value::Map(opted)),
        ("techniques".into(), Value::List(techniques)),
    ])
}

fn exclusivity_reason(provider: &str, shot: &str, document: Option<&Value>) -> Option<String> {
    let caps = capabilities(provider, document);
    let Some(Value::List(groups)) = caps.get("exclusive_inputs") else { return None };
    let notes = caps.get("exclusivity_notes")?;
    let paired = groups.iter().any(|group| {
        let Some(items) = group.as_list() else { return false };
        let names: Vec<String> = items.iter().map(py_str).collect();
        names.iter().any(|n| n == "startImage") && names.iter().any(|n| n == "referenceImages")
    });
    let template = notes.get("startImage|referenceImages").and_then(|v| v.as_str()).unwrap_or("");
    if !paired || template.trim().is_empty() { return None; }
    Some(template.replace("{shot}", shot))
}

fn frame_references(frame: &Value) -> Vec<String> {
    for key in ["reference_images", "referenceImages"] {
        let found = text_items(frame_field(frame, key));
        if !found.is_empty() { return found; }
    }
    vec![]
}

fn shot_directives(frames: &[Value], provider: &str, movie_refs: &[String], default_duration: f64, document: Option<&Value>) -> Vec<Value> {
    let chained_any = frames.iter().any(|f| chain_source(f).is_some());
    let mut out = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let index = offset + 1;
        let shot = frame_id(frame, index);
        let source = chain_source(frame);
        let planned = planned_duration(frame, default_duration);
        let (generated, hold) = generation_seconds(planned, source.is_some(), opens_with_exit(frame), provider, document);
        let own = frame_references(frame);
        let mut directive = vec![
            ("shot".into(), Value::Str(shot.clone())),
            ("planned_seconds".into(), num_value(planned)),
            ("generated_seconds".into(), num_value(generated)),
            ("hold_seconds".into(), num_value(hold)),
            ("source_in".into(), num_value(hold)),
            ("source_out".into(), num_value(py_round4(hold + planned))),
            ("chained".into(), Value::Bool(source.is_some())),
        ];
        if source.is_none() {
            if !own.is_empty() || (chained_any && (!own.is_empty() || !movie_refs.is_empty())) {
                let refs = if own.is_empty() { movie_refs.to_vec() } else { own };
                directive.push(("referenceImages".into(), Value::List(refs.into_iter().map(Value::Str).collect())));
            }
            out.push(Value::Map(directive));
            continue;
        }
        let mut image = vec![("sourceFrame".into(), Value::Str(source.unwrap()))];
        if let Some(raw) = frame_field(frame, "join") {
            if let Some(at) = as_float(raw.get("at_seconds")) {
                image.push(("atSeconds".into(), num_value(at)));
            }
        }
        directive.push(("startImage".into(), Value::Map(image)));
        let dropped = if own.is_empty() { movie_refs.to_vec() } else { own };
        directive.push(("dropped_references".into(), Value::List(dropped.into_iter().map(Value::Str).collect())));
        if let Some(reason) = exclusivity_reason(provider, &shot, document) {
            directive.push(("reason".into(), Value::Str(reason)));
        }
        out.push(Value::Map(directive));
    }
    out
}

fn enrich_prompts(document: &Value, frames: &[Value], provider: &str, extra_locks: &[String], default_duration: f64, bases: &[String]) -> Value {
    let prep = collect_prep(document, frames, provider, extra_locks, default_duration);
    let mut prompts = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, offset + 1);
        let base = bases.get(offset).cloned().unwrap_or_else(|| frame.get("prompt").map(py_str).unwrap_or_default());
        let locks = prep.get("locks").and_then(|m| m.get(&shot)).and_then(|v| v.as_list()).cloned().unwrap_or_default();
        let opted = prep.get("opted").and_then(|m| m.get(&shot)).and_then(|v| v.as_list()).cloned().unwrap_or_default();
        let rendered = call_port("continuity_locks", "render_with_locks", &Value::Map(vec![
            ("base".into(), Value::Str(base)),
            ("lock_lines".into(), Value::List(locks)),
            ("opted".into(), Value::List(opted)),
        ]));
        prompts.push(rendered);
    }
    Value::List(vec![Value::List(prompts), prep])
}

fn cut_list(directives: &[Value]) -> Vec<Value> {
    directives.iter().map(|item| {
        Value::Map(["shot", "source_in", "source_out", "planned_seconds", "generated_seconds"].iter().map(|key| {
            ((*key).to_string(), item.get(key).cloned().unwrap_or(Value::Null))
        }).collect())
    }).collect()
}

fn dropped_references(directives: &[Value]) -> Vec<Value> {
    let mut dropped = Vec::new();
    for item in directives {
        if item.get("dropped_references").is_none() { continue; }
        dropped.push(Value::Map(vec![
            ("shot".into(), item.get("shot").cloned().unwrap_or(Value::Null)),
            ("references".into(), Value::List(text_items(item.get("dropped_references")).into_iter().map(Value::Str).collect())),
            ("reason".into(), Value::Str(item.get("reason").map(py_str).unwrap_or_default())),
        ]));
    }
    dropped
}

fn with_generated_duration(frame: &Value, generated: f64) -> Value {
    let mut prepared = match frame.as_map() {
        Some(map) => map.clone(),
        None => vec![],
    };
    let mut copied = match frame.get("provider_parameters").and_then(|v| v.as_map()) {
        Some(map) => map.clone(),
        None => vec![],
    };
    map_set(&mut copied, "duration_seconds", num_value(generated));
    map_set(&mut prepared, "provider_parameters", Value::Map(copied));
    Value::Map(prepared)
}

fn attach_plan(payload: &Value, sections: &Value) -> Value {
    let mut out = match payload.as_map() {
        Some(map) => map.clone(),
        None => vec![],
    };
    if let Some(items) = sections.as_map() {
        for (key, value) in items {
            if matches!(value, Value::Null) { continue; }
            if matches!(value, Value::List(items) if items.is_empty()) { continue; }
            if matches!(value, Value::Map(items) if items.is_empty()) { continue; }
            map_set(&mut out, key, value.clone());
        }
    }
    Value::Map(out)
}

fn dedupe_warnings(items: &[Value]) -> Vec<Value> {
    let mut seen = Vec::new();
    let mut ordered = Vec::new();
    for item in items {
        let code = item.get("code").map(py_str).unwrap_or_default();
        let shot = match item.get("shot") {
            None | Some(Value::Null) => None,
            Some(value) => Some(py_str(value)),
        };
        let message = item.get("message").map(py_str).unwrap_or_default();
        let key = (code.clone(), shot.clone().unwrap_or_default(), message.clone());
        if code.is_empty() || seen.iter().any(|s| s == &key) { continue; }
        seen.push(key);
        let mut row = warning_row(&code, shot.as_deref(), &message, &item.get("recommendation").map(py_str).unwrap_or_default());
        if let Some(Value::Str(character)) = item.get("character") {
            if let Value::Map(map) = &mut row {
                map.push(("character".into(), Value::Str(character.clone())));
            }
        }
        ordered.push(row);
    }
    ordered
}

fn warnings_in(data: &Value) -> Vec<Value> {
    let Some(Value::List(raw)) = data.get("prep_warnings") else { return vec![] };
    dedupe_warnings(&raw.iter().filter(|item| item.as_map().is_some()).cloned().collect::<Vec<_>>())
}

fn merged_warnings(packet: &Value, fresh: &[Value]) -> Vec<Value> {
    let kept: Vec<Value> = warnings_in(packet).into_iter().filter(|item| {
        let code = item.get("code").and_then(|v| v.as_str()).unwrap_or("");
        code != "SHORT_BEAT" && code != "KNOWN_DRIFT"
    }).collect();
    let mut all = kept;
    all.extend(fresh.iter().cloned());
    dedupe_warnings(&all)
}

fn frame_parameters(frame: &Value) -> Value {
    let mut params = Vec::new();
    if let Some(Value::Map(raw)) = frame.get("provider_parameters") {
        params.extend(raw.clone());
    }
    for key in ["duration_seconds", "title", "scene", "sound", "speech_lines"] {
        let Some(value) = frame.get(key) else { continue };
        if matches!(value, Value::Null) || matches!(value, Value::Str(s) if s.is_empty()) { continue; }
        if params.iter().any(|(k, _)| k == key) { continue; }
        if key == "speech_lines" {
            if let Value::Str(s) = value {
                if !s.trim().is_empty() {
                    params.push((key.into(), Value::List(vec![Value::Str(s.trim().to_string())])));
                    continue;
                }
            }
        }
        params.push((key.into(), value.clone()));
    }
    if let Some((_, speech)) = params.iter().find(|(k, _)| k == "speech_lines") {
        let plain = plain_speech(speech);
        if let Some(slot) = params.iter_mut().find(|(k, _)| k == "speech_lines") {
            slot.1 = Value::List(plain.into_iter().map(Value::Str).collect());
        }
    }
    Value::Map(params)
}

fn plain_speech(raw: &Value) -> Vec<String> {
    match raw {
        Value::Str(s) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Value::Map(_) => {
            let line = raw.get("line").or_else(|| raw.get("text"));
            match line {
                Some(Value::Str(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
                _ => vec![],
            }
        }
        Value::List(items) => items.iter().flat_map(plain_speech).collect(),
        _ => vec![],
    }
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let document = payload.get("document").cloned().unwrap_or(Value::Map(vec![]));
    let frames = match payload.get("frames") {
        Some(Value::List(items)) => items.clone(),
        _ => match document.get("frames") {
            Some(Value::List(items)) => items.clone(),
            _ => vec![],
        },
    };
    let provider = payload.get("provider").and_then(|v| v.as_str()).unwrap_or("generic");
    let default_duration = as_float(payload.get("default_duration")).unwrap_or(8.0);
    let result = match call.as_str() {
        "duration_warnings" => Value::List(duration_warnings(&frames)),
        "short_beat_warnings" => Value::List(short_beat_warnings(&frames, provider, payload.get("document"), default_duration)),
        "validate_joins" => Value::List(validate_joins(&frames).into_iter().map(Value::Str).collect()),
        "generation_seconds" => {
            let (generated, hold) = generation_seconds(
                as_float(payload.get("planned")).unwrap_or(0.0),
                matches!(payload.get("chained"), Some(Value::Bool(true))),
                matches!(payload.get("exit_open"), Some(Value::Bool(true))),
                provider,
                payload.get("document"),
            );
            Value::List(vec![num_value(generated), num_value(hold)])
        }
        "padding_errors" => Value::List(padding_errors(&frames, provider, default_duration, payload.get("document")).into_iter().map(Value::Str).collect()),
        "match_techniques" => Value::List(match_techniques(&frames, provider, payload.get("document"))),
        "collect_prep" => collect_prep(&document, &frames, provider, &text_items(payload.get("extra_locks")), default_duration),
        "shot_directives" => Value::List(shot_directives(&frames, provider, &text_items(payload.get("movie_refs")), default_duration, payload.get("document"))),
        "exclusivity_reason" => exclusivity_reason(provider, payload.get("shot").and_then(|v| v.as_str()).unwrap_or(""), payload.get("document")).map(Value::Str).unwrap_or(Value::Null),
        "enrich_prompts" => enrich_prompts(
            &document,
            &frames,
            provider,
            &text_items(payload.get("extra_locks")),
            default_duration,
            &match payload.get("bases") {
                Some(Value::List(items)) => items.iter().map(py_str).collect::<Vec<_>>(),
                _ => vec![],
            },
        ),
        "cut_list" => Value::List(cut_list(payload.get("directives").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]))),
        "dropped_references" => Value::List(dropped_references(payload.get("directives").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]))),
        "with_generated_duration" => with_generated_duration(
            payload.get("frame").unwrap_or(&Value::Map(vec![])),
            as_float(payload.get("generated")).unwrap_or(0.0),
        ),
        "attach_plan" => attach_plan(payload.get("payload").unwrap_or(&Value::Map(vec![])), payload.get("sections").unwrap_or(&Value::Map(vec![]))),
        "dedupe_warnings" => Value::List(dedupe_warnings(payload.get("items").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]))),
        "warnings_in" => Value::List(warnings_in(payload.get("data").unwrap_or(&Value::Null))),
        "merged_warnings" => Value::List(merged_warnings(
            payload.get("packet").unwrap_or(&Value::Map(vec![])),
            payload.get("fresh").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]),
        )),
        "opens_with_exit" => Value::Bool(opens_with_exit(payload.get("frame").unwrap_or(&Value::Map(vec![])))),
        "frame_references" => Value::List(frame_references(payload.get("frame").unwrap_or(&Value::Map(vec![]))).into_iter().map(Value::Str).collect()),
        "prompted_parameters" => {
            let frame = payload.get("frame").cloned().unwrap_or(Value::Map(vec![]));
            let mut merged = frame_parameters(&frame);
            let planning = call_port("planning_fields", "planning_frame_fields", &frame);
            if let (Value::Map(map), Some(items)) = (&mut merged, planning.as_map()) {
                for (k, v) in items {
                    if !map.iter().any(|(key, _)| key == k) {
                        map.push((k.clone(), v.clone()));
                    }
                }
            }
            merged
        }
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
