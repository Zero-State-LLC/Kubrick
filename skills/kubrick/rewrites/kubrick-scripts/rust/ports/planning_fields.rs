include!("../common.rs");

fn frame_keys() -> &'static [&'static str] {
    &[
        "join","opens_with","prop_states","characters","wardrobe","apply_techniques","action",
        "reference_images","cast","start_frame","counts","shot_id","screen_side","axis_change",
        "light_states","object_states","keep","camera","cut","framing","end_framing","continuity","location_ref",
    ]
}

fn prep_keys() -> &'static [&'static str] {
    &["audio_strategy","budget_cap_credits","model","input_mode","as_of","drift_max_age_days","capability_max_age_days"]
}

fn root_keys() -> &'static [&'static str] {
    &[
        "props","characters","short_beat_threshold_seconds","location","counts","locks","keep","delivery",
        "audio_strategy","budget_cap_credits","model","input_mode","as_of","drift_max_age_days","capability_max_age_days",
    ]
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
    let map = value?.as_map()?;
    let _ = map;
    let mut kept = Vec::new();
    for key in ["size", "angle", "move", "focus"] {
        if let Some(v) = value.unwrap().get(key) {
            if !matches!(v, Value::Null) {
                if let Some(text) = text_value(v) {
                    kept.push((key.to_string(), text));
                }
            }
        }
    }
    if let Some(v) = value.unwrap().get("lens_mm") {
        if !matches!(v, Value::Null) {
            if let Some(n) = lens_number(v) {
                kept.push(("lens_mm".into(), n));
            }
        }
    }
    if kept.is_empty() { None } else { Some(Value::Map(kept)) }
}

fn planning_frame_fields(spec: &Value) -> Value {
    let mut found = Vec::new();
    for key in frame_keys() {
        if *key == "camera" { continue; }
        if let Some(v) = spec.get(key) {
            if !matches!(v, Value::Null) {
                found.push((key.to_string(), v.clone()));
            }
        }
    }
    if let Some(camera) = carried_camera(spec.get("camera")) {
        found.push(("camera".into(), camera));
    }
    Value::Map(found)
}

fn pick_keys(source: &Value, keys: &[&str]) -> Value {
    let mut found = Vec::new();
    for key in keys {
        if let Some(v) = source.get(key) {
            if !matches!(v, Value::Null) {
                found.push((key.to_string(), v.clone()));
            }
        }
    }
    Value::Map(found)
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Some(Value::List(items)) => items.iter().filter_map(|item| match item {
            Value::Str(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        }).collect(),
        _ => vec![],
    }
}

fn packet_locks(packet: &Value) -> Vec<String> {
    match packet.get("shared_constraints") {
        Some(shared) if shared.as_map().is_some() => string_list(shared.get("character_locks")),
        _ => vec![],
    }
}

fn collect_locks(source: &Value) -> Vec<String> {
    let mut found = string_list(source.get("character_locks"));
    for item in string_list(source.get("production_constraints")) {
        let lower = item.to_lowercase();
        if lower.starts_with("character-lock:") || lower.starts_with("identity-lock:") {
            if let Some((_, rest)) = item.split_once(':') {
                found.push(rest.trim().to_string());
            }
        }
    }
    found
}

fn document_from_packet(packet: &Value) -> Value {
    let mut doc = Vec::new();
    for key in ["characters", "props", "location", "counts"] {
        if packet.get(key).and_then(|v| v.as_map()).is_some() {
            doc.push((key.to_string(), packet.get(key).cloned().unwrap()));
        }
    }
    for key in ["locks", "keep"] {
        if let Some(Value::List(items)) = packet.get(key) {
            if !items.is_empty() {
                doc.push((key.to_string(), Value::List(items.clone())));
            }
        }
    }
    let locks = packet_locks(packet);
    if !locks.is_empty() {
        doc.push(("character_locks".into(), Value::List(locks.into_iter().map(Value::Str).collect())));
    }
    if matches!(packet.get("strict"), Some(Value::Bool(true))) {
        doc.push(("strict".into(), Value::Bool(true)));
    }
    if let Some(v) = packet.get("short_beat_threshold_seconds") {
        if matches!(v, Value::Int(_) | Value::Float(_)) {
            doc.push(("short_beat_threshold_seconds".into(), v.clone()));
        }
    }
    if let Value::Map(prep) = pick_keys(packet, prep_keys()) {
        doc.extend(prep);
    }
    Value::Map(doc)
}

fn document_from_sources(graph: &Value, storyboard: Option<&Value>) -> Value {
    let mut doc = Vec::new();
    let mut locks = collect_locks(graph);
    if let Some(board) = storyboard {
        if board.as_map().is_some() {
            if let Value::Map(root) = pick_keys(board, root_keys()) {
                doc.extend(root);
            }
            if matches!(board.get("strict"), Some(Value::Bool(true))) {
                doc.push(("strict".into(), Value::Bool(true)));
            }
            locks.extend(collect_locks(board));
        }
    }
    if !locks.is_empty() {
        let mut uniq = Vec::new();
        for lock in locks {
            if !uniq.contains(&lock) { uniq.push(lock); }
        }
        doc.push(("character_locks".into(), Value::List(uniq.into_iter().map(Value::Str).collect())));
    }
    for key in ["characters", "props", "location", "counts"] {
        if !doc.iter().any(|(k, _)| k == key) && graph.get(key).and_then(|v| v.as_map()).is_some() {
            doc.push((key.to_string(), graph.get(key).cloned().unwrap()));
        }
    }
    if !doc.iter().any(|(k, _)| k == "locks") {
        if let Some(Value::List(items)) = graph.get("locks") {
            if !items.is_empty() {
                doc.push(("locks".into(), Value::List(items.clone())));
            }
        }
    }
    if matches!(graph.get("strict"), Some(Value::Bool(true))) && !doc.iter().any(|(k, _)| k == "strict") {
        doc.push(("strict".into(), Value::Bool(true)));
    }
    if !doc.iter().any(|(k, _)| k == "short_beat_threshold_seconds") {
        if let Some(v) = graph.get("short_beat_threshold_seconds") {
            if !matches!(v, Value::Null) {
                doc.push(("short_beat_threshold_seconds".into(), v.clone()));
            }
        }
    }
    Value::Map(doc)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let result = match call.as_str() {
        "planning_frame_fields" => planning_frame_fields(&payload),
        "planning_root_fields" => pick_keys(&payload, root_keys()),
        "prep_fields" => pick_keys(&payload, prep_keys()),
        "carried_camera" => carried_camera(Some(&payload)).unwrap_or(Value::Null),
        "document_from_packet" => document_from_packet(&payload),
        "document_from_sources" => document_from_sources(payload.get("graph").unwrap_or(&Value::Map(vec![])), payload.get("storyboard")),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
