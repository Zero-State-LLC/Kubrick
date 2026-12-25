include!("../common.rs");

fn complete_surface(brief: &Value) -> Value {
    let empty = Value::Map(vec![]);
    let supplied = match brief.get("surface_output") {
        Some(v) if v.truthy() => v,
        _ => &empty,
    };
    let convergence_default = brief.get("convergence_effect").cloned().unwrap_or(Value::Str("relation becomes materially visible".into()));
    let pick = |key: &str, fallback: Value| -> Value {
        if let Some(v) = supplied.get(key) { v.clone() } else { brief.get(key).cloned().unwrap_or(fallback) }
    };
    let light = if let Some(v) = supplied.get("light") {
        v.clone()
    } else if let Some(v) = brief.get("light") {
        v.clone()
    } else {
        brief.get("lighting").cloned().unwrap_or(Value::List(vec![]))
    };
    let material = if let Some(v) = supplied.get("material") {
        v.clone()
    } else if let Some(v) = brief.get("material") {
        v.clone()
    } else {
        brief.get("materials").cloned().unwrap_or(Value::List(vec![]))
    };
    Value::Map(vec![
        ("audience_prompt".into(), pick("audience_prompt", Value::Str(String::new()))),
        ("geometry".into(), pick("geometry", Value::List(vec![]))),
        ("light".into(), light),
        ("material".into(), material),
        ("state_differentials".into(), pick("state_differentials", Value::List(vec![]))),
        ("convergence".into(), if let Some(v) = supplied.get("convergence") { v.clone() } else { Value::List(vec![convergence_default]) }),
        ("residue".into(), pick("residue", Value::List(vec![]))),
    ])
}

fn main() {
    let args = args();
    if args.len() == 1 { return; }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let brief = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    println!("{}", dumps_indent2(&complete_surface(&brief)));
}
