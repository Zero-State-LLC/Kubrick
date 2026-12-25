include!("../common.rs");

fn score_map(report: &Value) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    if let Some(Value::Map(dims)) = report.get("dimensions") {
        for (k, v) in dims {
            if v.as_map().is_some() {
                let score = match v.get("score") {
                    Some(Value::Float(n)) => *n,
                    Some(Value::Int(n)) => *n as f64,
                    _ => 0.0,
                };
                out.push((k.clone(), score));
            }
        }
    }
    out
}

fn get_score(map: &[(String, f64)], key: &str) -> Option<f64> {
    map.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
}

fn main() {
    let args = args();
    let current_path = flag_value(&args, "--current").unwrap_or_default();
    let output = flag_value(&args, "--output").unwrap_or_default();
    let iteration: i64 = flag_value(&args, "--iteration").and_then(|s| s.parse().ok()).unwrap_or(0);
    let max_iterations: i64 = flag_value(&args, "--max-iterations").and_then(|s| s.parse().ok()).unwrap_or(3);
    if current_path.is_empty() || output.is_empty() || flag_value(&args, "--iteration").is_none() {
        eprintln!("govern_correction_iteration.py: error: missing required arguments");
        std::process::exit(2);
    }
    let current = load_mapping_file(&current_path).unwrap_or(Value::Map(vec![]));
    let previous = flag_value(&args, "--previous").map(|p| load_mapping_file(&p).unwrap_or(Value::Map(vec![])));
    if current.get_str("overall_status") == "NOT_COMPUTABLE" {
        let msg = "current fidelity report is NOT_COMPUTABLE; correction iteration cannot be governed";
        if matches!(env::var("KUBRICK_DIAGNOSTICS").unwrap_or_default().to_lowercase().as_str(), "json" | "1" | "true") {
            let payload = Value::Map(vec![
                ("schema_version".into(), Value::Str("1.0.0".into())),
                ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
                ("code".into(), Value::Str("FIDELITY_NOT_COMPUTABLE".into())),
                ("exit_code".into(), Value::Int(4)),
                ("message".into(), Value::Str(msg.into())),
                ("reason_vector".into(), Value::List(vec![Value::Str("FIDELITY_NOT_COMPUTABLE".into())])),
                ("context".into(), Value::Map(vec![("current".into(), Value::Str(current_path.clone()))])),
                ("recoverable".into(), Value::Bool(true)),
            ]);
            eprintln!("{}", dumps_sorted_compact(&payload));
        } else {
            eprintln!("{msg}");
        }
        std::process::exit(4);
    }
    let cur = score_map(&current);
    let prev = previous.as_ref().map(score_map).unwrap_or_default();
    let mut improved: Vec<String> = cur.iter().filter(|(k, v)| get_score(&prev, k).map(|p| *v > p + 1e-9).unwrap_or(false)).map(|(k, _)| k.clone()).collect();
    let mut regressed: Vec<String> = cur.iter().filter(|(k, v)| get_score(&prev, k).map(|p| *v < p - 1e-9).unwrap_or(false)).map(|(k, _)| k.clone()).collect();
    let mut unchanged: Vec<String> = cur.iter().filter(|(k, v)| *v < 0.9 && get_score(&prev, k).map(|p| (*v - p).abs() <= 1e-9).unwrap_or(true)).map(|(k, _)| k.clone()).collect();
    improved.sort();
    regressed.sort();
    unchanged.sort();
    let mut reasons = Vec::new();
    let decision = if current.get_str("overall_status") == "PASS" {
        "PASS"
    } else if !regressed.is_empty() && regressed.iter().any(|k| matches!(k.as_str(), "state" | "ownership" | "residue" | "convergence" | "continuity")) {
        reasons.push("critical passing dimension regressed");
        "STOP_REGRESSION"
    } else if iteration >= max_iterations {
        reasons.push("maximum correction iterations reached");
        "STOP_LIMIT"
    } else if previous.is_some() && improved.is_empty() {
        reasons.push("no fidelity dimension improved");
        "STOP_NO_PROGRESS"
    } else if !unchanged.is_empty() && iteration >= 2 {
        reasons.push("persistent failures require operator judgment");
        "HUMAN_REVIEW"
    } else {
        "CONTINUE"
    };
    let mut payload = vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("source_graph_id".into(), Value::Str(if current.get("source_graph_id").is_some() { current.get_str("source_graph_id") } else { "unknown".into() })),
        ("frame_id".into(), Value::Str(if current.get("frame_id").is_some() { current.get_str("frame_id") } else { "unknown".into() })),
        ("previous_report_id".into(), previous.as_ref().and_then(|p| p.get("report_id").cloned()).unwrap_or(Value::Null)),
        ("current_report_id".into(), Value::Str(if current.get("report_id").is_some() { current.get_str("report_id") } else { "unknown".into() })),
        ("iteration".into(), Value::Int(iteration)),
        ("max_iterations".into(), Value::Int(max_iterations)),
        ("improved".into(), Value::List(improved.into_iter().map(Value::Str).collect())),
        ("regressed".into(), Value::List(regressed.into_iter().map(Value::Str).collect())),
        ("unchanged_failures".into(), Value::List(unchanged.into_iter().map(Value::Str).collect())),
        ("decision".into(), Value::Str(decision.into())),
        ("reason_vector".into(), Value::List(reasons.into_iter().map(|s| Value::Str(s.into())).collect())),
    ];
    let tmp = Value::Map(payload.clone());
    let digest = sha256_hex(dumps_sorted(&tmp).as_bytes());
    payload.push(("iteration_id".into(), Value::Str(digest[..16].to_string())));
    let text = yaml_safe_dump(&Value::Map(payload));
    let _ = write_text(&output, &text);
    print!("{text}");
    println!();
    std::process::exit(if decision == "PASS" || decision == "CONTINUE" { 0 } else { 2 });
}
