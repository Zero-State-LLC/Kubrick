include!("../common.rs");

fn package_name(module: &str) -> &str {
    match module {
        "yaml" => "PyYAML",
        "jsonschema" => "jsonschema",
        other => other,
    }
}

fn dependency_missing(module: &str) -> Value {
    let package = package_name(module);
    Value::Map(vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("status".into(), Value::Str("DEPENDENCY_UNAVAILABLE".into())),
        ("code".into(), Value::Str("DEPENDENCY_MISSING".into())),
        ("exit_code".into(), Value::Int(4)),
        ("message".into(), Value::Str(format!("{package} is required; install it with `python3 -m pip install -r requirements.txt`"))),
        ("reason_vector".into(), Value::List(vec![Value::Str("DEPENDENCY_MISSING".into())])),
        ("context".into(), Value::Map(vec![
            ("package".into(), Value::Str(package.into())),
            ("module".into(), Value::Str(module.into())),
            ("install".into(), Value::Str("python3 -m pip install -r requirements.txt".into())),
        ])),
        ("recoverable".into(), Value::Bool(true)),
    ])
}

fn importable(module: &str) -> bool {
    // The original observes whether the Python module can be imported.
    std::process::Command::new("python3")
        .args(["-c", &format!("import importlib.util,sys; sys.exit(0 if importlib.util.find_spec({module:?}) else 1)")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn missing_modules(modules: &[String]) -> Vec<String> {
    let mut missing: Vec<String> = modules.iter().filter(|m| !importable(m)).cloned().collect();
    missing.sort();
    missing.dedup();
    missing
}

fn action_requirements(manifest: &Value, intent: &str, action: &str) -> Vec<String> {
    let key = format!("{intent}.{action}");
    match manifest.get("action_requirements").and_then(|t| t.get(&key)) {
        Some(Value::List(items)) => items.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect(),
        _ => vec![],
    }
}

fn main() {
    let args = args();
    if args.len() == 1 {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    match call.as_str() {
        "package_name" => println!("{}", package_name(&payload.get_str("module"))),
        "dependency_missing" => println!("{}", dumps_indent2(&dependency_missing(&payload.get_str("module")))),
        "missing_modules" => {
            let mut mods = Vec::new();
            if let Some(Value::List(items)) = payload.get("modules") {
                for item in items {
                    if let Value::Str(s) = item { mods.push(s.clone()); }
                }
            }
            println!("{}", dumps_indent2(&Value::List(missing_modules(&mods).into_iter().map(Value::Str).collect())));
        }
        "action_requirements" => {
            let req = action_requirements(payload.get("manifest").unwrap_or(&Value::Map(vec![])), &payload.get_str("intent"), &payload.get_str("action"));
            println!("{}", dumps_indent2(&Value::List(req.into_iter().map(Value::Str).collect())));
        }
        "yaml_load" => {
            let text = payload.get_str("text");
            let value = parse_yaml(&text).unwrap_or(Value::Null);
            println!("{}", dumps_indent2(&value));
        }
        "yaml_dump" => {
            let data = payload.get("data").cloned().unwrap_or(Value::Null);
            print!("{}", yaml_safe_dump(&data));
        }
        "require_module" => {
            let module = payload.get_str("module");
            if !importable(&module) {
                let diag = dependency_missing(&module);
                if matches!(env::var("KUBRICK_DIAGNOSTICS").unwrap_or_default().to_lowercase().as_str(), "json" | "1" | "true") {
                    eprintln!("{}", dumps_sorted_compact(&diag));
                } else {
                    eprintln!("{}", diag.get_str("message"));
                }
                std::process::exit(4);
            }
            println!("ok");
        }
        _ => {}
    }
}
