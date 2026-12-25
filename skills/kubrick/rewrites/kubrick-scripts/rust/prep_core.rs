fn closed(action: &str, code: &str, message: &str) -> Value {
    Value::Map(vec![
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("authority".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("action".into(), Value::Str(action.into())),
        ("code".into(), Value::Str(code.into())),
        ("message".into(), Value::Str(message.into())),
        ("executes".into(), Value::Bool(false)),
    ])
}

fn frame_label_matches(frame: &Value, shot: &Value) -> bool {
    let label = py_str(shot);
    ["frame_id", "shot_id"].iter().any(|key| {
        frame.get(key).map(|v| !matches!(v, Value::Null) && py_str(v) == label).unwrap_or(false)
    })
}

fn timeline(plan: &Value) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let mut cursor = 0.0;
    let rows = match plan.get("edit_plan") {
        Some(Value::List(items)) => items.iter().filter(|r| r.as_map().is_some()).cloned().collect::<Vec<_>>(),
        _ => vec![],
    };
    for row in rows {
        let start_in = as_number(row.get("in"));
        let end_out = as_number(row.get("out"));
        if start_in.is_none() || end_out.is_none() || end_out.unwrap() < start_in.unwrap() {
            return Err(format!("edit_plan row for shot {} has invalid in/out", py_repr_shot(row.get("shot"))));
        }
        let start_in = start_in.unwrap();
        let end_out = end_out.unwrap();
        let end = cursor + (end_out - start_in);
        out.push(Value::Map(vec![
            ("shot".into(), row.get("shot").cloned().unwrap_or(Value::Null)),
            ("source".into(), row.get("source").cloned().unwrap_or(Value::Null)),
            ("in".into(), Value::Float(start_in)),
            ("out".into(), Value::Float(end_out)),
            ("start".into(), Value::Float(py_round(cursor, 4))),
            ("end".into(), Value::Float(py_round(end, 4))),
        ]));
        cursor = end;
    }
    Ok(out)
}

fn py_repr_shot(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".into(),
        Some(Value::Str(s)) => format!("'{s}'"),
        Some(other) => py_str(other),
    }
}

fn line_text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.split_whitespace().collect::<Vec<_>>().join(" ")),
        _ => None,
    }
}

fn canon_block(document: &Value, plan_path: &str) -> Option<String> {
    if document.get("canon_locks").is_none() {
        return None;
    }
    let raw_path = document.get("canon_locks");
    let Some(Value::Str(path_text)) = raw_path else {
        return Some("LOCK_CANON_UNREADABLE canon_locks must be a file path".into());
    };
    if path_text.trim().is_empty() {
        return Some("LOCK_CANON_UNREADABLE canon_locks must be a file path".into());
    }
    let base = Path::new(plan_path).canonicalize().unwrap_or_else(|_| PathBuf::from(plan_path));
    let base_dir = base.parent().unwrap_or(Path::new("."));
    let resolved = resolve_canon(Path::new(path_text.trim()), base_dir);
    let loaded = load_structured(&resolved.display().to_string(), None);
    let mut findings: Vec<String> = Vec::new();
    match loaded {
        Err(err) => findings.push(format!("LOCK_CANON_UNREADABLE cannot load canon locks {}: {err}", resolved.display())),
        Ok(canon) => {
            let table = canon_by_id(&canon);
            let Some(table) = table else {
                findings.push(format!("LOCK_CANON_UNREADABLE canon locks {} has no locks list", resolved.display()));
                return first_finding(findings);
            };
            if let Some(Value::List(locks)) = document.get("locks") {
                for lock in locks {
                    if lock.as_map().is_some() {
                        findings.extend(lock_drift(lock, &table));
                    }
                }
            }
        }
    }
    first_finding(findings)
}

fn first_finding(findings: Vec<String>) -> Option<String> {
    if findings.is_empty() {
        return None;
    }
    let rest = if findings.len() > 1 { format!(" (+{} more)", findings.len() - 1) } else { String::new() };
    Some(format!("{}{rest}", findings[0]))
}

fn resolve_canon(path: &Path, base_dir: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    let mut folders = vec![base_dir.to_path_buf()];
    let mut cur = base_dir.to_path_buf();
    while cur.pop() {
        folders.push(cur.clone());
    }
    folders.push(env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    for folder in folders {
        let candidate = folder.join(path);
        if candidate.is_file() {
            return candidate;
        }
    }
    base_dir.join(path)
}

fn canon_by_id(raw: &Value) -> Option<Vec<(String, Value)>> {
    let locks = raw.get("locks")?;
    let Value::List(items) = locks else { return None };
    let mut found = Vec::new();
    for lock in items {
        if let Some(Value::Str(id)) = lock.get("id") {
            found.push((id.trim().to_string(), lock.clone()));
        }
    }
    Some(found)
}

fn lock_drift(lock: &Value, canon: &[(String, Value)]) -> Vec<String> {
    let ident = lock.get("id").map(py_str).unwrap_or_default().trim().to_string();
    let canon_id = match lock.get("canon_id") {
        Some(Value::Str(s)) if !s.trim().is_empty() => s.trim().to_string(),
        _ => ident.clone(),
    };
    if canon_id.is_empty() {
        return vec![];
    }
    let Some((_, source)) = canon.iter().find(|(id, _)| id == &canon_id) else {
        if canon_id != ident {
            return vec![format!("LOCK_CANON_MISSING lock {ident} names canon_id {canon_id}, not in canon")];
        }
        return vec![];
    };
    let mut found = Vec::new();
    for field in ["positive", "negative"] {
        let mine = line_text(lock.get(field));
        let theirs = line_text(source.get(field));
        if mine != theirs {
            found.push(format!("LOCK_CANON_DRIFT lock {ident} {field} differs from canon {canon_id}"));
        }
    }
    let mine_flag = matches!(lock.get("critical"), Some(Value::Bool(true)));
    let canon_flag = matches!(source.get("critical"), Some(Value::Bool(true)));
    if mine_flag != canon_flag {
        found.push(format!("LOCK_CANON_DRIFT lock {ident} critical differs from canon {canon_id}"));
    }
    found
}

fn prepare(input: &str, provider: &str, takes_path: Option<&str>, take_values: &[String], accept: bool) -> Result<(Value, Value), Value> {
    let raw = match load_structured(input, None) {
        Ok(value) => value,
        Err(err) => return Err(closed("", "INPUT_INVALID", &format!("cannot load plan: {err}"))),
    };
    if raw.as_map().is_none() {
        return Err(closed("", "INPUT_INVALID", "storyboard plan must be a mapping"));
    }
    if let Some(drift) = canon_block(&raw, input) {
        let code = drift.split_whitespace().next().unwrap_or("LOCK_CANON_DRIFT");
        return Err(closed("", code, &drift));
    }
    let overrides = match parse_take_overrides(take_values) {
        Ok(found) => found,
        Err(err) => return Err(closed("", "TAKE_OVERRIDE_INVALID", &err)),
    };
    let takes = match load_takes(takes_path) {
        Ok(found) => found,
        Err(err) => return Err(closed("", "INPUT_INVALID", &format!("cannot load takes: {err}"))),
    };
    let plan = match retime(&raw, provider, &takes, accept, &overrides) {
        Ok(value) => value,
        Err(err) => return Err(closed("", "RETIME_NOT_COMPUTABLE", &err)),
    };
    if !matches!(plan.get("status"), Some(Value::Str(s)) if s == "PROPOSED") {
        let code = plan.get("code").map(py_str).unwrap_or_else(|| "RETIME_NOT_COMPUTABLE".into());
        let message = plan.get("message").map(py_str).unwrap_or_else(|| "retime did not produce a PROPOSED plan".into());
        return Err(closed("", &code, &message));
    }
    Ok((raw, plan))
}

fn emit_payload(output: Option<&str>, action: &str, mut payload: Value) -> i32 {
    if let Value::Map(map) = &mut payload {
        map_set(map, "action", Value::Str(action.into()));
        if map.iter().all(|(k, _)| k != "executes") {
            map.push(("executes".into(), Value::Bool(false)));
        }
    }
    if let Some(path) = output {
        if let Err(err) = write_structured_py(path, &payload) {
            eprintln!("{err}");
            return 1;
        }
    } else {
        print!("{}", pyyaml_dump(&payload));
        println!();
    }
    if matches!(payload.get("status"), Some(Value::Str(s)) if s == "PROPOSED") { 0 } else { 4 }
}
