include!("../common.rs");

fn warning(code: &str, shot: &str, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), Value::Str(shot.into())),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn main() {
    let args = args();
    if args.len() == 1 { return; }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    if call == "parse_take_overrides" {
        let mut found: Vec<(String, String)> = Vec::new();
        if let Some(Value::List(values)) = payload.get("values") {
            for value in values {
                let text = match value { Value::Str(s) => s.clone(), _ => String::new() };
                let (shot, wanted, sep) = match text.split_once('=') {
                    Some((a, b)) => (a.trim().to_string(), b.trim().to_string(), true),
                    None => (text.trim().to_string(), String::new(), false),
                };
                if !sep || shot.is_empty() || wanted.is_empty() {
                    eprintln!("--take expects <shot>=<take_id>, got '{text}'");
                    std::process::exit(1);
                }
                if let Some(prev) = found.iter().find(|(k, _)| k == &shot) {
                    if prev.1 != wanted {
                        eprintln!("--take gives shot {shot} two takes: {}, {wanted}", prev.1);
                        std::process::exit(1);
                    }
                } else {
                    found.push((shot, wanted));
                }
            }
        }
        println!("{}", dumps_indent2(&Value::Map(found.into_iter().map(|(k, v)| (k, Value::Str(v))).collect())));
        return;
    }
    if call == "select_take" {
        let matches = payload.get("matches").and_then(|v| v.as_list()).cloned().unwrap_or_default();
        let shot = payload.get_str("shot");
        let mut labels = Vec::new();
        if let Some(Value::List(items)) = payload.get("labels") {
            for item in items {
                if let Value::Str(s) = item { labels.push(s.clone()); }
            }
        }
        labels.sort();
        let overrides = payload.get("overrides").cloned().unwrap_or(Value::Map(vec![]));
        for label in &labels {
            if let Some(wanted) = overrides.get(label).and_then(|v| v.as_str()) {
                for take in &matches {
                    let id = take.get_str("take_id");
                    if id.trim() == wanted {
                        println!("{}", dumps_indent2(&Value::List(vec![take.clone(), Value::Null])));
                        return;
                    }
                }
                let warn = warning("TAKE_NOT_FOUND", &shot, &format!("shot {shot} has no take {wanted}"), "check --take against take_id values in takes.yaml");
                println!("{}", dumps_indent2(&Value::List(vec![Value::Null, warn])));
                return;
            }
        }
        let selected: Vec<Value> = matches.iter().filter(|t| matches!(t.get("selected"), Some(Value::Bool(true)))).cloned().collect();
        if selected.len() > 1 {
            let warn = warning("TAKE_AMBIGUOUS", &shot, &format!("shot {shot} has {} takes marked selected", selected.len()), "set selected true on exactly one take for this shot");
            println!("{}", dumps_indent2(&Value::List(vec![Value::Null, warn])));
            return;
        }
        if selected.len() == 1 {
            println!("{}", dumps_indent2(&Value::List(vec![selected[0].clone(), Value::Null])));
            return;
        }
        if matches.is_empty() {
            println!("{}", dumps_indent2(&Value::List(vec![Value::Null, Value::Null])));
            return;
        }
        if matches.len() == 1 {
            println!("{}", dumps_indent2(&Value::List(vec![matches[0].clone(), Value::Null])));
            return;
        }
        let warn = warning("TAKE_AMBIGUOUS", &shot, &format!("shot {shot} has several takes and none is selected"), "set selected true on exactly one take for this shot");
        println!("{}", dumps_indent2(&Value::List(vec![Value::Null, warn])));
    }
}
