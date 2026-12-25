include!("../common.rs");

fn field_label(field: &str) -> String {
    if field == "motif_ownership" {
        return "motif ownership".into();
    }
    if let Some(stem) = field.strip_suffix("_states") {
        return format!("{} state", stem.replace('_', " "));
    }
    field.replace('_', " ")
}

fn set_score(expected: &Value, observed: &Value) -> (f64, Vec<String>) {
    let mut e = Vec::new();
    if let Some(items) = expected.as_list() {
        for x in items {
            let s = match x { Value::Str(s) => s.trim().to_lowercase(), _ => String::new() };
            if !s.is_empty() && !e.contains(&s) { e.push(s); }
        }
    }
    let mut o = Vec::new();
    if let Some(items) = observed.as_list() {
        for x in items {
            let s = match x { Value::Str(s) => s.trim().to_lowercase(), _ => String::new() };
            if !s.is_empty() && !o.contains(&s) { o.push(s); }
        }
    }
    if e.is_empty() {
        return (1.0, vec![]);
    }
    let mut missing: Vec<String> = e.iter().filter(|x| !o.contains(x)).cloned().collect();
    missing.sort();
    let score = ((e.len() - missing.len()) as f64) / (e.len() as f64);
    ((score * 10000.0).round() / 10000.0, missing)
}

fn status(score: f64) -> &'static str {
    if score >= 0.9 { "PASS" } else if score >= 0.7 { "WARN" } else { "FAIL" }
}

fn compare(expected: &Value, observation: &Value) -> Value {
    if expected.get("graph_id") != observation.get("source_graph_id") {
        let dims = ["geometry","state","ownership","object","light","material","residue","convergence","continuity"];
        let mut d = Vec::new();
        for k in dims {
            d.push((k.to_string(), Value::Map(vec![
                ("score".into(), Value::Int(0)),
                ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
                ("evidence".into(), Value::List(vec![])),
            ])));
        }
        return Value::Map(vec![
            ("schema_version".into(), Value::Str("1.0.0".into())),
            ("report_id".into(), Value::Str("graph-mismatch".into())),
            ("source_graph_id".into(), expected.get("graph_id").cloned().unwrap_or(Value::Str("unknown".into()))),
            ("frame_id".into(), observation.get("frame_id").cloned().unwrap_or(Value::Str("unknown".into()))),
            ("dimensions".into(), Value::Map(d)),
            ("overall_status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("mismatches".into(), Value::List(vec![Value::Map(vec![
                ("dimension".into(), Value::Str("continuity".into())),
                ("code".into(), Value::Str("GRAPH_ID_MISMATCH".into())),
                ("expected".into(), expected.get("graph_id").cloned().unwrap_or(Value::Null)),
                ("observed".into(), observation.get("source_graph_id").cloned().unwrap_or(Value::Null)),
                ("severity".into(), Value::Str("critical".into())),
            ])])),
            ("correction_packet".into(), Value::Map(vec![
                ("preserve".into(), Value::List(vec![])),
                ("change".into(), Value::List(vec![])),
                ("prohibit".into(), Value::List(vec![Value::Str("do not change source graph identity".into())])),
            ])),
        ]);
    }
    let empty = Value::Map(vec![]);
    let mut frame = expected;
    if let Some(Value::List(frames)) = expected.get("frames") {
        if let Some(found) = frames.iter().find(|f| f.get("frame_id") == observation.get("frame_id")) {
            frame = found;
        }
    }
    let observed = observation.get("observed").unwrap_or(&empty);
    let mut dimensions: Vec<(String, Value)> = Vec::new();
    let mut mismatches = Vec::new();
    let mut preserve = Vec::new();
    let mut change = Vec::new();
    let empty_list = Value::List(vec![]);
    let (gs, missing) = set_score(frame.get("geometry").unwrap_or(&empty_list), observed.get("geometry").unwrap_or(&empty_list));
    dimensions.push(("geometry".into(), Value::Map(vec![
        ("score".into(), Value::Float(gs)),
        ("status".into(), Value::Str(status(gs).into())),
        ("evidence".into(), Value::List(missing.iter().cloned().map(Value::Str).collect())),
    ])));
    let fields = [("state","node_states"),("ownership","motif_ownership"),("object","object_states"),("light","light_states"),("material","material_states")];
    for (dim, field) in fields {
        let exp = frame.get(field).cloned().unwrap_or(Value::Map(vec![]));
        let obs = observed.get(field).cloned().unwrap_or(Value::Map(vec![]));
        let mut items = Vec::new();
        if let Some(emap) = exp.as_map() {
            for (k, v) in emap {
                if obs.get(k) != Some(v) {
                    items.push((k.clone(), v.clone(), obs.get(k).cloned().unwrap_or(Value::Null)));
                }
            }
        }
        let elen = exp.as_map().map(|m| m.len()).unwrap_or(0);
        let score = if elen == 0 { 1.0 } else { (((elen - items.len()) as f64) / (elen as f64) * 10000.0).round() / 10000.0 };
        dimensions.push((dim.to_string(), Value::Map(vec![
            ("score".into(), Value::Float(score)),
            ("status".into(), Value::Str(status(score).into())),
            ("evidence".into(), Value::List(items.iter().map(|(k,v,o)| Value::Str(format!("({k:?}, {v:?}, {o:?})"))).collect())),
        ])));
        for (key, expv, obsv) in items {
            mismatches.push(Value::Map(vec![
                ("dimension".into(), Value::Str(dim.into())),
                ("code".into(), Value::Str(format!("{}_MISMATCH", field.to_uppercase()))),
                ("expected".into(), Value::Map(vec![(key.clone(), expv.clone())])),
                ("observed".into(), Value::Map(vec![(key.clone(), obsv)])),
                ("severity".into(), Value::Str("high".into())),
            ]));
            change.push(format!("set {} {} to {}", field_label(field), key, match expv { Value::Str(s) => s, other => format!("{other:?}") }));
        }
    }
    for (dim, field) in [("residue","residue"),("convergence","convergence_sites")] {
        let (score, items) = set_score(frame.get(field).unwrap_or(&empty_list), observed.get(field).unwrap_or(&empty_list));
        dimensions.push((dim.to_string(), Value::Map(vec![
            ("score".into(), Value::Float(score)),
            ("status".into(), Value::Str(status(score).into())),
            ("evidence".into(), Value::List(items.iter().cloned().map(Value::Str).collect())),
        ])));
        for item in items {
            mismatches.push(Value::Map(vec![
                ("dimension".into(), Value::Str(dim.into())),
                ("code".into(), Value::Str(format!("MISSING_{}", dim.to_uppercase()))),
                ("expected".into(), Value::Str(item.clone())),
                ("observed".into(), Value::Null),
                ("severity".into(), Value::Str("high".into())),
            ]));
            change.push(format!("restore {dim}: {item}"));
        }
    }
    let cont_keys = ["state","ownership","object","residue","convergence"];
    let mut cont = 1.0;
    for k in cont_keys {
        if let Some((_, d)) = dimensions.iter().find(|(n,_)| n == k) {
            let s = match d.get("score") { Some(Value::Float(n)) => *n, Some(Value::Int(n)) => *n as f64, _ => 0.0 };
            if s < cont { cont = s; }
        }
    }
    dimensions.push(("continuity".into(), Value::Map(vec![
        ("score".into(), Value::Float(cont)),
        ("status".into(), Value::Str(status(cont).into())),
        ("evidence".into(), Value::List(vec![])),
    ])));
    for item in &missing {
        mismatches.push(Value::Map(vec![
            ("dimension".into(), Value::Str("geometry".into())),
            ("code".into(), Value::Str("MISSING_GEOMETRY".into())),
            ("expected".into(), Value::Str(item.clone())),
            ("observed".into(), Value::Null),
            ("severity".into(), Value::Str("medium".into())),
        ]));
        change.push(format!("restore geometry: {item}"));
    }
    for (dim, data) in &dimensions {
        let s = match data.get("score") { Some(Value::Float(n)) => *n, Some(Value::Int(n)) => *n as f64, _ => 0.0 };
        if s >= 0.9 {
            preserve.push(format!("preserve {dim} fidelity"));
        }
    }
    let prohibit = vec![
        "no unexplained state reset".to_string(),
        "no lost residue".to_string(),
        "no ownership change unless declared".to_string(),
        "no named esoterica in audience prompt".to_string(),
    ];
    let mut sum = 0.0;
    for (_, d) in &dimensions {
        sum += match d.get("score") { Some(Value::Float(n)) => *n, Some(Value::Int(n)) => *n as f64, _ => 0.0 };
    }
    let average = ((sum / dimensions.len() as f64) * 10000.0).round() / 10000.0;
    let high = mismatches.iter().any(|m| matches!(m.get_str("severity").as_str(), "high" | "critical"));
    let overall = if average >= 0.9 && !high { "PASS" } else { "REVISE" };
    let payload = Value::Map(vec![
        ("expected".into(), expected.clone()),
        ("observation".into(), observation.clone()),
    ]);
    let report_id = sha256_hex(dumps_sorted(&payload).as_bytes())[..16].to_string();
    preserve.sort();
    preserve.dedup();
    change.sort();
    change.dedup();
    let mut prohibit_sorted = prohibit;
    prohibit_sorted.sort();
    Value::Map(vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("report_id".into(), Value::Str(report_id)),
        ("source_graph_id".into(), expected.get("graph_id").cloned().unwrap_or(Value::Null)),
        ("frame_id".into(), observation.get("frame_id").cloned().unwrap_or(Value::Null)),
        ("dimensions".into(), Value::Map(dimensions)),
        ("overall_status".into(), Value::Str(overall.into())),
        ("mismatches".into(), Value::List(mismatches)),
        ("correction_packet".into(), Value::Map(vec![
            ("preserve".into(), Value::List(preserve.into_iter().map(Value::Str).collect())),
            ("change".into(), Value::List(change.into_iter().map(Value::Str).collect())),
            ("prohibit".into(), Value::List(prohibit_sorted.into_iter().map(Value::Str).collect())),
        ])),
    ])
}

fn main() {
    let args = args();
    let expected = flag_value(&args, "--expected").unwrap_or_default();
    let observation = flag_value(&args, "--observation").unwrap_or_default();
    if expected.is_empty() || observation.is_empty() {
        eprintln!("compare_visual_observation.py: error: the following arguments are required: --expected, --observation");
        std::process::exit(2);
    }
    let result = compare(
        &load_mapping_file(&expected).unwrap_or(Value::Map(vec![])),
        &load_mapping_file(&observation).unwrap_or(Value::Map(vec![])),
    );
    let text = dumps_indent2(&result);
    if let Some(out) = flag_value(&args, "--output") {
        let _ = write_text(&out, &text);
    }
    println!("{text}");
    std::process::exit(if result.get_str("overall_status") == "PASS" { 0 } else { 1 });
}
