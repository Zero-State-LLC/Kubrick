include!("../common.rs");
include!("../path_safety.rs");

fn flag_ok(tok: &str) -> bool {
    let b = tok.as_bytes();
    if b.len() < 3 || b[0] != b'-' || b[1] != b'-' {
        return false;
    }
    if !b[2].is_ascii_lowercase() {
        return false;
    }
    b[3..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

fn positional_ok(tok: &str) -> bool {
    let b = tok.as_bytes();
    if b.is_empty() || b.len() > 128 {
        return false;
    }
    if !(b[0].is_ascii_alphanumeric()) {
        return false;
    }
    b[1..].iter().all(|c| c.is_ascii_alphanumeric() || matches!(*c, b'.' | b'_' | b':' | b'-'))
}

fn path_flag_names() -> &'static [&'static str] {
    &[
        "--brief", "--ledger", "--out", "--output", "--write-ledger", "--write_ledger", "--packet",
        "--graph", "--plan", "--storyboard", "--storyboard-plan", "--expected", "--observation-input",
        "--observation", "--input", "--jev-verdicts", "--board-judge-answers", "--evidence",
        "--artifact", "--schema", "--receipt", "--receipt-output", "--bundle", "--root",
        "--run-ledger", "--project", "--design", "--script", "--source", "--report", "--state",
        "--grok-packet", "--expected-state", "--previous-review", "--predictions", "--takes", "--answers",
    ]
}

fn write_flags() -> &'static [&'static str] {
    &["--out", "--output", "--write-ledger", "--write_ledger", "--receipt-output"]
}

fn validate_mcp(intent: &str, action: Option<&str>, args: &[String], intents: &Value, root: Option<&Path>) -> Result<Vec<String>, String> {
    let spec = match intents.get(intent) {
        Some(v) => v,
        None => return Err(format!("unknown intent '{intent}'")),
    };
    if let Some(action) = action {
        let empty_actions = Value::Map(vec![]);
        let actions = spec.get("actions").unwrap_or(&empty_actions);
        if actions.get(action).is_none() {
            return Err(format!("unknown action '{action}' for intent '{intent}'"));
        }
    }
    let mut cleaned = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let tok = &args[i];
        if tok.starts_with('-') {
            if tok == "-h" || tok == "--help" {
                return Err("help flags are not allowed via MCP args".into());
            }
            if !flag_ok(tok) {
                return Err(format!("disallowed flag form: '{tok}'"));
            }
            cleaned.push(tok.clone());
            if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                let value = &args[i + 1];
                if path_flag_names().contains(&tok.as_str()) {
                    resolve_bounded_path(value, write_flags().contains(&tok.as_str()), root, true, Some(true))?;
                }
                cleaned.push(value.clone());
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if !positional_ok(tok) {
            return Err(format!("disallowed positional token: '{tok}'"));
        }
        cleaned.push(tok.clone());
        i += 1;
    }
    Ok(cleaned)
}

fn json_list(payload: &Value, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(Value::List(items)) = payload.get(key) {
        for item in items {
            out.push(py_str(item));
        }
    }
    out
}

fn main() {
    let args = args();
    if args.len() == 1 {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let root_s = payload.get_str("root");
    let root = if root_s.is_empty() { None } else { Some(PathBuf::from(root_s)) };
    let root_ref = root.as_deref();
    match call.as_str() {
        "resolve_bounded_path" => {
            let for_write = matches!(payload.get("for_write"), Some(Value::Bool(true)));
            let allow = !matches!(payload.get("allow_skill_read"), Some(Value::Bool(false)));
            let enforce = match payload.get("enforce_project") {
                Some(Value::Bool(b)) => Some(*b),
                _ => None,
            };
            match resolve_bounded_path(&payload.get_str("raw"), for_write, root_ref, allow, enforce) {
                Ok(path) => println!("{}", path.display()),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            }
        }
        "load_structured" => match load_structured(&payload.get_str("path"), root_ref) {
            Ok(value) => println!("{}", dumps_indent2(&value)),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        },
        "write_structured" => {
            let data = payload.get("data").cloned().unwrap_or(Value::Null);
            match write_structured(&payload.get_str("path"), &data, root_ref) {
                Ok(path) => println!("{}", path.display()),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            }
        }
        "write_text_bounded" => match write_text_bounded(&payload.get_str("path"), &payload.get_str("text"), root_ref) {
            Ok(path) => println!("{}", path.display()),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        },
        "validate_mcp_tool_args" => {
            let action_s = payload.get_str("action");
            let action = if action_s.is_empty() { None } else { Some(action_s.as_str()) };
            let intents = payload.get("intents").cloned().unwrap_or(Value::Map(vec![]));
            match validate_mcp(&payload.get_str("intent"), action, &json_list(&payload, "args"), &intents, root_ref) {
                Ok(cleaned) => println!("{}", dumps_indent2(&Value::List(cleaned.into_iter().map(Value::Str).collect()))),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
            }
        }
        _ => {}
    }
}
