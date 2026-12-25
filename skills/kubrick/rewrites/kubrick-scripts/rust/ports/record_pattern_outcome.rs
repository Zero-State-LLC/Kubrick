include!("../common.rs");

fn as_f64(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Float(n)) => *n,
        Some(Value::Int(n)) => *n as f64,
        Some(Value::Str(s)) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn main() {
    let args = args();
    let compile = flag_value(&args, "--compile-receipt").unwrap_or_default();
    let project = flag_value(&args, "--project-id").unwrap_or_default();
    let output = flag_value(&args, "--output").unwrap_or_default();
    if compile.is_empty() || project.is_empty() || output.is_empty() {
        eprintln!("record_pattern_outcome.py: error: missing required arguments");
        std::process::exit(2);
    }
    let compile_receipt = load_mapping_file(&compile).unwrap_or(Value::Map(vec![]));
    let retrieval = flag_value(&args, "--retrieval-receipt")
        .map(|p| load_mapping_file(&p).unwrap_or(Value::Map(vec![])))
        .unwrap_or(Value::Map(vec![]));
    let rr = retrieval.get("retrieval_receipt").cloned().unwrap_or(retrieval.clone());
    let mut fidelity_paths = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--fidelity-report" {
            if let Some(v) = args.get(i + 1) { fidelity_paths.push(v.clone()); }
            i += 2;
            continue;
        }
        i += 1;
    }
    let mut notes = Vec::new();
    i = 1;
    while i < args.len() {
        if args[i] == "--note" {
            if let Some(v) = args.get(i + 1) { notes.push(Value::Str(v.clone())); }
            i += 2;
            continue;
        }
        i += 1;
    }
    let mut scores = Vec::new();
    for path in &fidelity_paths {
        let report = load_mapping_file(path).unwrap_or(Value::Map(vec![]));
        if let Some(Value::Map(dims)) = report.get("dimensions") {
            let mut vals = Vec::new();
            for (_, d) in dims {
                if d.as_map().is_some() {
                    match d.get("score") {
                        Some(Value::Int(n)) => vals.push(*n as f64),
                        Some(Value::Float(n)) => vals.push(*n),
                        _ => {}
                    }
                }
            }
            if !vals.is_empty() {
                scores.push(vals.iter().sum::<f64>() / vals.len() as f64);
            }
        }
    }
    let selected = {
        let a = compile_receipt.get_str("selected_primary");
        if !a.is_empty() { Value::Str(a) } else { rr.get("selected_primary_grammar").cloned().unwrap_or(Value::Null) }
    };
    let supporting = rr.get("selected_supporting_grammars").cloned().unwrap_or(Value::List(vec![]));
    let feasibility = flag_value(&args, "--production-feasibility").and_then(|s| s.parse::<f64>().ok()).map(Value::Float).unwrap_or(Value::Null);
    let visual = if scores.is_empty() { Value::Null } else { Value::Float(((scores.iter().sum::<f64>() / scores.len() as f64) * 10000.0).round() / 10000.0) };
    let payoff = match flag_value(&args, "--payoff-realized") {
        Some(v) => Value::Bool(v == "true"),
        None => Value::Null,
    };
    let cultural = match flag_value(&args, "--cultural-boundary-respected") {
        Some(v) => Value::Bool(v == "true"),
        None => Value::Null,
    };
    let outcome = flag_value(&args, "--outcome").unwrap_or_else(|| "UNREVIEWED".into());
    let status = if compile_receipt.get("status").is_some() { compile_receipt.get_str("status") } else { "NOT_COMPUTABLE".into() };
    let mut payload = vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("project_id".into(), Value::Str(project)),
        ("source_compile_receipt".into(), Value::Str(compile)),
        ("compile_status".into(), Value::Str(status.clone())),
        ("selected_patterns".into(), Value::Map(vec![
            ("primary".into(), selected),
            ("supporting".into(), supporting),
        ])),
        ("signals".into(), Value::Map(vec![
            ("retrieval_confidence".into(), Value::Float(as_f64(rr.get("confidence")))),
            ("graph_valid".into(), Value::Bool(status == "COMPILED")),
            ("anti_slop_pass".into(), Value::Bool(status == "COMPILED")),
            ("production_feasibility".into(), feasibility),
            ("visual_fidelity".into(), visual),
            ("correction_iterations".into(), Value::Int(fidelity_paths.len() as i64)),
            ("payoff_realized".into(), payoff),
            ("cultural_boundary_respected".into(), cultural),
        ])),
        ("outcome".into(), Value::Map(vec![
            ("status".into(), Value::Str(outcome)),
            ("notes".into(), Value::List(notes)),
        ])),
        ("authority".into(), Value::Map(vec![
            ("state".into(), Value::Str("OBSERVATION".into())),
            ("automatic_corpus_change_allowed".into(), Value::Bool(false)),
        ])),
    ];
    let tmp = Value::Map(payload.clone());
    let digest = sha256_hex(dumps_sorted_compact(&tmp).as_bytes());
    payload.push(("receipt_id".into(), Value::Str(digest[..16].to_string())));
    let text = yaml_safe_dump(&Value::Map(payload));
    let _ = write_text(&output, &text);
    print!("{text}");
    println!();
}
