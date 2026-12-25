include!("../common.rs");

fn unique(value: Option<&Value>) -> Vec<String> {
    let mut ordered = Vec::new();
    if let Some(Value::List(items)) = value {
        for item in items {
            if let Value::Str(s) = item {
                if !ordered.contains(s) {
                    ordered.push(s.clone());
                }
            }
        }
    }
    ordered
}

fn shot_label(shot: &Value, index: usize) -> String {
    match shot.get("title") {
        Some(Value::Str(s)) if !s.trim().is_empty() => s.clone(),
        _ => index.to_string(),
    }
}

fn reference_cap_error(movie: &Value, limits: &Value) -> Value {
    let cap = match limits.get("max_references") {
        Some(Value::Int(n)) if *n >= 0 => *n,
        _ => return Value::Null,
    };
    let base = unique(movie.get("referenceImages"));
    let mut count = base.len() as i64;
    let mut place = "movie".to_string();
    if let Some(Value::List(shots)) = movie.get("shots") {
        for (offset, shot) in shots.iter().enumerate() {
            if shot.as_map().is_none() { continue; }
            let mut merged = base.clone();
            for item in unique(shot.get("referenceImages")) {
                if !merged.contains(&item) { merged.push(item); }
            }
            if (merged.len() as i64) > count {
                count = merged.len() as i64;
                place = format!("shot {}", shot_label(shot, offset + 1));
            }
        }
    }
    if count <= cap {
        return Value::Null;
    }
    let model = match limits.get("model") {
        Some(v) if v.truthy() => py_str(v),
        _ => "model".into(),
    };
    Value::Str(format!("REFERENCE_CAP_EXCEEDED: {count} references exceed {model} max_references {cap} on {place}"))
}

fn native_audio_warnings(movie: &Value, limits: &Value) -> Value {
    if !matches!(limits.get("native_audio"), Some(Value::Bool(false))) {
        return Value::List(vec![]);
    }
    let model = match limits.get("model") {
        Some(v) if v.truthy() => py_str(v),
        _ => "model".into(),
    };
    let mut found = Vec::new();
    if let Some(Value::List(shots)) = movie.get("shots") {
        for (offset, shot) in shots.iter().enumerate() {
            if shot.as_map().is_none() { continue; }
            if shot.get("audio").and_then(|a| a.get("speech")).is_some() {
                let label = shot_label(shot, offset + 1);
                found.push(Value::Map(vec![
                    ("code".into(), Value::Str("NATIVE_AUDIO_UNSUPPORTED".into())),
                    ("shot".into(), Value::Str(label.clone())),
                    ("message".into(), Value::Str(format!("{label} requests speech but {model} has no native audio"))),
                    ("recommendation".into(), Value::Str("record dialogue separately and lay it in the edit".into())),
                ]));
            }
        }
    }
    Value::List(found)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let empty = Value::Map(vec![]);
    let movie = payload.get("movie").unwrap_or(&empty);
    let limits = payload.get("limits").unwrap_or(&empty);
    if call == "model_limits" {
        let provider = payload.get_str("provider");
        let document = payload.get("document");
        let model = document.and_then(|d| d.get("model")).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        // jsonschema is absent here, so the original model lookup returns no default model.
        let name = model.map(Value::Str).unwrap_or(Value::Null);
        println!("{}", dumps_indent2(&Value::Map(vec![("model".into(), name)])));
        return;
    }
    if call == "native_audio_warnings" {
        println!("{}", dumps_indent2(&native_audio_warnings(movie, limits)));
    } else {
        println!("{}", dumps_indent2(&reference_cap_error(movie, limits)));
    }
}
