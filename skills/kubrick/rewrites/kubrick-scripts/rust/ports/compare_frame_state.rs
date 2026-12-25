include!("../common.rs");

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::List(items)) => items.iter().map(|item| match item {
            Value::Str(s) => s.clone(),
            Value::Int(n) => n.to_string(),
            Value::Float(n) => format!("{}", n),
            Value::Bool(true) => "True".into(),
            Value::Bool(false) => "False".into(),
            Value::Null => "None".into(),
            _ => String::new(),
        }).collect(),
        _ => vec![],
    }
}

fn py_list(items: &[String]) -> String {
    let inner = items.iter().map(|s| format!("'{}'", s.replace('\'', "\\'"))).collect::<Vec<_>>().join(", ");
    format!("[{inner}]")
}

fn mapping_or_empty(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Map(_)) => v.cloned().unwrap(),
        _ => Value::Map(vec![]),
    }
}

fn deltas(left: &Value, right: &Value) -> Value {
    let fields = ["node_states", "motif_ownership", "object_states", "light_states", "material_states"];
    let mut out = Vec::new();
    for field in fields {
        let a = mapping_or_empty(left.get(field));
        let b = mapping_or_empty(right.get(field));
        let mut keys: Vec<String> = Vec::new();
        if let Some(m) = a.as_map() { for (k, _) in m { if !keys.contains(k) { keys.push(k.clone()); } } }
        if let Some(m) = b.as_map() { for (k, _) in m { if !keys.contains(k) { keys.push(k.clone()); } } }
        keys.sort();
        let mut changed = Vec::new();
        for key in keys {
            if a.get(&key) != b.get(&key) {
                changed.push((key.clone(), Value::Map(vec![
                    ("from".into(), a.get(&key).cloned().unwrap_or(Value::Null)),
                    ("to".into(), b.get(&key).cloned().unwrap_or(Value::Null)),
                ])));
            }
        }
        if !changed.is_empty() {
            out.push((field.to_string(), Value::Map(changed)));
        }
    }
    Value::Map(out)
}

fn lost(left: &Value, right: &Value, key: &str) -> Vec<String> {
    let a = strings(left.get(key));
    let b = strings(right.get(key));
    let mut out: Vec<String> = a.into_iter().filter(|x| !b.contains(x)).collect();
    out.sort();
    out.dedup();
    out
}

fn compare(document: &Value) -> Value {
    let storyboard = mapping_or_empty(Some(document));
    let mut frames = Vec::new();
    if let Some(Value::List(items)) = storyboard.get("frames") {
        for item in items {
            frames.push(mapping_or_empty(Some(item)));
        }
    }
    let mut errors = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        match frame.get("frame_id") {
            Some(Value::Str(s)) if !s.trim().is_empty() => {}
            _ => errors.push(format!("frame {} lacks a non-empty string frame_id", index + 1)),
        }
    }
    if document.as_map().is_none() {
        errors = vec!["storyboard is not a mapping".into()];
    }
    let mut transitions = Vec::new();
    let status;
    if !errors.is_empty() {
        status = "NOT_COMPUTABLE";
    } else {
        for pair in frames.windows(2) {
            let left = &pair[0];
            let right = &pair[1];
            let a = left.get_str("frame_id");
            let b = right.get_str("frame_id");
            let residue = lost(left, right, "residue");
            let convergence = lost(left, right, "convergence_sites");
            let resets = strings(right.get("prohibited_resets"));
            if !residue.is_empty() {
                errors.push(format!("{a}->{b} lost residue: {}", py_list(&residue)));
            }
            if !convergence.is_empty() {
                errors.push(format!("{a}->{b} lost convergence: {}", py_list(&convergence)));
            }
            if !resets.is_empty() {
                errors.push(format!("{b} contains prohibited resets: {}", py_list(&resets)));
            }
            let bad = !residue.is_empty() || !convergence.is_empty() || !resets.is_empty();
            transitions.push(Value::Map(vec![
                ("from".into(), Value::Str(a)),
                ("to".into(), Value::Str(b)),
                ("deltas".into(), deltas(left, right)),
                ("residue_lost".into(), Value::List(residue.into_iter().map(Value::Str).collect())),
                ("convergence_lost".into(), Value::List(convergence.into_iter().map(Value::Str).collect())),
                ("required_mutations".into(), Value::List(strings(right.get("required_mutations")).into_iter().map(Value::Str).collect())),
                ("status".into(), Value::Str(if bad { "INVALID".into() } else { "VALID".into() })),
            ]));
        }
        status = if errors.is_empty() { "VALID" } else { "INVALID" };
    }
    Value::Map(vec![
        ("storyboard_id".into(), storyboard.get("storyboard_id").cloned().unwrap_or(Value::Null)),
        ("transition_count".into(), Value::Int(transitions.len() as i64)),
        ("transitions".into(), Value::List(transitions)),
        ("status".into(), Value::Str(status.into())),
        ("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())),
    ])
}

fn main() {
    let args = args();
    let path = match flag_value(&args, "--storyboard") {
        Some(v) => v,
        None => {
            eprintln!("compare_frame_state.py: error: the following arguments are required: --storyboard");
            std::process::exit(2);
        }
    };
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let document = if path.ends_with(".json") {
        parse_json(&text).unwrap_or(Value::Null)
    } else {
        parse_yaml(&text).unwrap_or(Value::Null)
    };
    let result = compare(&document);
    let rendered = dumps_indent2(&result);
    if let Some(out) = flag_value(&args, "--output") {
        let _ = write_text(&out, &rendered);
    }
    println!("{rendered}");
    let code = match result.get_str("status").as_str() {
        "VALID" => 0,
        "INVALID" => 1,
        _ => 4,
    };
    std::process::exit(code);
}
