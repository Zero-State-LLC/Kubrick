include!("../common.rs");

fn diagnostic(status: &str, code: &str, exit_code: i64, message: &str) -> Value {
    Value::Map(vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("status".into(), Value::Str(status.into())),
        ("code".into(), Value::Str(code.into())),
        ("exit_code".into(), Value::Int(exit_code)),
        ("message".into(), Value::Str(message.into())),
        ("reason_vector".into(), Value::List(vec![Value::Str(code.into())])),
        ("context".into(), Value::Map(vec![])),
        ("recoverable".into(), Value::Bool(true)),
    ])
}

fn wants_json() -> bool {
    matches!(
        env::var("KUBRICK_DIAGNOSTICS").unwrap_or_default().to_lowercase().as_str(),
        "json" | "1" | "true"
    )
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let status = flag_value(&args, "--status").unwrap_or_else(|| "NOT_COMPUTABLE".into());
    let code = flag_value(&args, "--code").unwrap_or_else(|| "TEST".into());
    let message = flag_value(&args, "--message").unwrap_or_else(|| "msg".into());
    let exit_code = flag_value(&args, "--exit-code").and_then(|s| s.parse().ok()).unwrap_or(4);
    let payload = diagnostic(&status, &code, exit_code, &message);
    if wants_json() {
        eprintln!("{}", dumps_sorted_compact(&payload));
    } else {
        eprintln!("{}", message);
    }
    if flag_present(&args, "--abort") {
        std::process::exit(exit_code as i32);
    }
}
