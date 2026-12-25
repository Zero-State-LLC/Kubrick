include!("../common.rs");

fn required() -> &'static [&'static str] {
    &[
        "manifest_version","name","version","host","runtime_profiles","intents","legacy_aliases",
        "artifact_types","schemas","providers","recipes","optional_integrations","authority_classes","exit_codes",
    ]
}

fn declared_action(key: &str, intents: &Value) -> bool {
    let Some((intent, action)) = key.split_once('.') else { return false };
    let Some(spec) = intents.get(intent) else { return false };
    spec.get("actions").and_then(|a| a.get(action)).is_some()
}

fn validate_manifest(data: &Value, root: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    let Some(map) = data.as_map() else {
        return vec!["manifest root must be an object".into()];
    };
    let _ = map;
    let mut missing: Vec<String> = required().iter().filter(|k| data.get(k).is_none()).map(|k| k.to_string()).collect();
    missing.sort();
    if !missing.is_empty() {
        errors.push(format!("missing top-level keys: {}", missing.join(", ")));
        return errors;
    }
    if data.get_str("name") != "kubrick" { errors.push("name must be 'kubrick'".into()); }
    if data.get_str("host") != "hermes" { errors.push("host must be 'hermes' on the main branch".into()); }
    if !matches!(data.get("manifest_version"), Some(Value::Int(1))) {
        errors.push("unsupported manifest_version".into());
    }
    let profiles_ok = data.get("runtime_profiles").and_then(|v| v.as_map()).map(|m| {
        ["prose","stdlib","validation","dev"].iter().all(|k| m.iter().any(|(n,_)| n == k))
    }).unwrap_or(false);
    if !profiles_ok {
        errors.push("runtime_profiles must define prose, stdlib, validation, and dev".into());
    }
    let empty = Value::Map(vec![]);
    let intents = match data.get("intents") {
        Some(v) if v.as_map().map(|m| !m.is_empty()).unwrap_or(false) => v,
        _ => {
            errors.push("intents must be a non-empty object".into());
            &empty
        }
    };
    if let Some(items) = intents.as_map() {
        for (intent, spec) in items {
            if spec.as_map().is_none() {
                errors.push(format!("intent '{intent}' must be an object"));
                continue;
            }
            let actions_ok = spec.get("actions").and_then(|v| v.as_map()).map(|m| !m.is_empty()).unwrap_or(false);
            if !actions_ok {
                errors.push(format!("intent '{intent}' must define actions"));
                continue;
            }
            if let Some(default) = spec.get("default_action") {
                if !matches!(default, Value::Null) && spec.get("actions").and_then(|a| a.get(&py_str(default))).is_none() {
                    errors.push(format!("intent '{intent}' default action '{}' is not declared", py_str(default)));
                }
            }
            if let Some(actions) = spec.get("actions").and_then(|v| v.as_map()) {
                for (action, script) in actions {
                    let ok = script.as_str().map(|s| root.join("scripts").join(s).is_file()).unwrap_or(false);
                    if !ok {
                        let shown = script.as_str().map(|s| format!("'{s}'")).unwrap_or_else(|| py_str(script));
                        errors.push(format!("intent '{intent}' action '{action}' references missing script {shown}"));
                    }
                }
            }
        }
    }
    if data.get("action_requirements").is_some() {
        match data.get("action_requirements") {
            Some(Value::Map(table)) => {
                for (key, modules) in table {
                    if !declared_action(key, intents) {
                        errors.push(format!("action_requirements key '{key}' does not name a declared intent action"));
                    }
                    let valid = matches!(modules, Value::List(items) if !items.is_empty() && items.iter().all(|m| matches!(m, Value::Str(s) if s == "yaml" || s == "jsonschema")));
                    if !valid {
                        errors.push(format!("action_requirements '{key}' must be a non-empty list drawn from jsonschema, yaml"));
                    }
                }
            }
            _ => errors.push("action_requirements must be an object".into()),
        }
    }
    match data.get("legacy_aliases") {
        Some(Value::Map(aliases)) => {
            for (alias, spec) in aliases {
                if spec.as_map().is_none() {
                    errors.push(format!("alias '{alias}' must be an object"));
                    continue;
                }
                let intent = spec.get("intent").map(py_str).unwrap_or_else(|| "None".into());
                let action = spec.get("action").cloned().unwrap_or(Value::Null);
                if intents.get(&intent).is_none() {
                    errors.push(format!("alias '{alias}' references unknown intent '{intent}'"));
                } else if intents.get(&intent).and_then(|s| s.get("actions")).and_then(|a| a.get(&py_str(&action))).is_none() {
                    errors.push(format!("alias '{alias}' references unknown action {intent}:{}", py_str(&action)));
                }
            }
        }
        _ => errors.push("legacy_aliases must be an object".into()),
    }
    match data.get("schemas") {
        Some(Value::List(schemas)) if !schemas.is_empty() => {
            for relative in schemas {
                let ok = relative.as_str().map(|s| root.join(s).is_file()).unwrap_or(false);
                if !ok {
                    let shown = relative.as_str().map(|s| format!("'{s}'")).unwrap_or_else(|| py_str(relative));
                    errors.push(format!("schema path is missing: {shown}"));
                }
            }
            let mut disk = Vec::new();
            if let Ok(entries) = fs::read_dir(root.join("schemas")) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        let name = path.file_name().unwrap().to_string_lossy().to_string();
                        if name.ends_with(".json") || name.ends_with(".yaml") || name.ends_with(".yml") {
                            disk.push(format!("schemas/{name}"));
                        }
                    }
                }
            }
            disk.sort();
            let listed: Vec<String> = schemas.iter().filter_map(|s| s.as_str().map(|v| v.to_string())).collect();
            let mut orphaned: Vec<String> = disk.into_iter().filter(|s| !listed.contains(s)).collect();
            orphaned.sort();
            orphaned.dedup();
            if !orphaned.is_empty() {
                errors.push(format!("schemas/ contains unregistered files: {}", orphaned.join(", ")));
            }
        }
        _ => errors.push("schemas must be a non-empty list".into()),
    }
    let providers_ok = matches!(data.get("providers"), Some(Value::List(items)) if items.iter().any(|v| v.as_str() == Some("generic")));
    if !providers_ok { errors.push("providers must include generic".into()); }
    if !matches!(data.get("artifact_types"), Some(Value::List(items)) if !items.is_empty()) {
        errors.push("artifact_types must be a non-empty list".into());
    }
    if data.get("recipes").and_then(|v| v.as_map()).is_none() {
        errors.push("recipes must be an object".into());
    }
    let authority = ["PROPOSED","OBSERVATION","NOT_COMPUTABLE","AUTHORITATIVE_EXTERNAL"];
    let auth_ok = matches!(data.get("authority_classes"), Some(Value::List(items)) if items.len()==4 && items.iter().zip(authority).all(|(v, a)| v.as_str()==Some(a)));
    if !auth_ok {
        errors.push("authority_classes must preserve proposal-only local authority ordering".into());
    }
    let codes_ok = data.get("exit_codes").and_then(|v| v.as_map()).map(|m| {
        let mut keys: Vec<_> = m.iter().map(|(k,_)| k.clone()).collect();
        keys.sort();
        keys == ["0","1","2","3","4"]
    }).unwrap_or(false);
    if !codes_ok {
        errors.push("exit_codes must define stable codes 0 through 4".into());
    }
    errors
}

fn python_json_error(text: &str) -> String {
    // The original reports CPython json.loads error text. Ask the same decoder.
    let script = "import json,sys; json.loads(sys.stdin.read())";
    let mut child = std::process::Command::new("python3")
        .args(["-c", script])
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("python3");
    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(text.as_bytes());
    }
    let out = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let last = err.lines().last().unwrap_or("invalid JSON").trim();
    last.strip_prefix("json.decoder.JSONDecodeError: ").unwrap_or(last).to_string()
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let path = flag_value(&args, "--path").unwrap_or_else(|| skill_root().join("kubrick.manifest.yaml").display().to_string());
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => {
            eprintln!("manifest missing: {path}");
            std::process::exit(1);
        }
    };
    let data = match parse_json(&text) {
        Ok(value) => value,
        Err(_) => {
            let detail = python_json_error(&text);
            eprintln!("manifest must use stdlib-readable JSON/YAML syntax: {detail}");
            std::process::exit(1);
        }
    };
    let root = skill_root();
    let errors = validate_manifest(&data, &root);
    println!("{}", dumps_indent2(&Value::List(errors.into_iter().map(Value::Str).collect())));
}
