include!("../common.rs");

fn importable(module: &str) -> bool {
    std::process::Command::new("python3")
        .args(["-c", &format!("import {module}")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn main() {
    let args = args();
    if args.len() == 1 {
        return;
    }
    let module = flag_value(&args, "--missing").unwrap_or_else(|| "yaml".into());
    let missing = !importable(&module);
    let package = if module == "yaml" { "PyYAML" } else if module == "jsonschema" { "jsonschema" } else { module.as_str() };
    let report = Value::Map(vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("status".into(), Value::Str("DEPENDENCY_UNAVAILABLE".into())),
        ("code".into(), Value::Str("DEPENDENCY_MISSING".into())),
        ("exit_code".into(), Value::Int(4)),
        ("message".into(), Value::Str(format!("{package} is required; install it with `python3 -m pip install -r requirements.txt`"))),
        ("reason_vector".into(), Value::List(vec![Value::Str("DEPENDENCY_MISSING".into())])),
        ("context".into(), Value::Map(vec![
            ("package".into(), Value::Str(package.into())),
            ("module".into(), Value::Str(module.clone())),
            ("install".into(), Value::Str("python3 -m pip install -r requirements.txt".into())),
        ])),
        ("recoverable".into(), Value::Bool(true)),
        ("missing".into(), Value::Bool(missing)),
    ]);
    println!("{}", dumps_indent2(&report));
}
