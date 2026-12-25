include!("../common.rs");

fn norm_list(v: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(Value::List(items)) = v {
        for item in items {
            let s = match item {
                Value::Str(s) => s.trim().to_lowercase(),
                other => format!("{:?}", other).to_lowercase(),
            };
            // Python str(v).strip().lower()
            let s = match item {
                Value::Str(s) => s.trim().to_lowercase(),
                Value::Int(n) => n.to_string(),
                Value::Float(n) => format!("{}", n),
                Value::Bool(true) => "true".into(),
                Value::Bool(false) => "false".into(),
                Value::Null => "none".into(),
                _ => String::new(),
            };
            if !s.trim().is_empty() {
                out.push(s);
            }
        }
    }
    out
}

fn violation(gate: &str, code: &str, evidence: Value, repair: &str) -> Value {
    Value::Map(vec![
        ("gate".into(), Value::Str(gate.into())),
        ("code".into(), Value::Str(code.into())),
        ("evidence".into(), evidence),
        ("repair".into(), Value::Str(repair.into())),
    ])
}

fn audit(packet: &Value) -> Value {
    let mut violations = Vec::new();
    let empty_list = Value::List(vec![]);
    let empty_map = Value::Map(vec![]);
    let motifs = packet.get("motifs").unwrap_or(&empty_list);
    let channels = packet.get("channels").unwrap_or(&empty_map);
    let sites = packet.get("convergence_sites").unwrap_or(&empty_list);
    let cultural = packet.get("cultural_sources").unwrap_or(&empty_list);
    let actions = packet.get("causal_actions").unwrap_or(&empty_list);
    let claims = packet.get("interpretation_claims").unwrap_or(&empty_list);

    let action_len = actions.as_list().map(|v| v.len()).unwrap_or(0);
    if action_len == 0 {
        violations.push(violation("U", "NO_CAUSAL_ACTION", Value::List(vec![]), "Add at least one observable action whose consequence changes later behavior."));
    }
    if let Some(ms) = motifs.as_list() {
        for motif in ms {
            let df = motif.get_str("dramatic_function");
            if df.trim().is_empty() {
                violations.push(violation(
                    "U",
                    "MOTIF_WITHOUT_DRAMATIC_FUNCTION",
                    Value::List(vec![motif.get("motif_id").cloned().unwrap_or(Value::Null)]),
                    "Assign a causal dramatic function or remove the motif.",
                ));
            }
            if let Some(recs) = motif.get("recurrences").and_then(|v| v.as_list()) {
                for (offset, rec) in recs.iter().enumerate().skip(1) {
                    let mutation = rec.get_str("mutation").trim().to_lowercase();
                    if mutation.is_empty() || mutation == "none" || mutation == "unchanged" || mutation == "same" {
                        violations.push(violation(
                            "Q",
                            "RECURRENCE_WITHOUT_MUTATION",
                            Value::List(vec![
                                motif.get("motif_id").cloned().unwrap_or(Value::Null),
                                Value::Int((offset + 1) as i64),
                            ]),
                            "Mutate ownership, scale, rhythm, state, function, or consequence.",
                        ));
                    }
                }
            }
        }
    }
    let mut nonempty: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(ch) = channels.as_map() {
        for (name, values) in ch {
            if values.truthy() {
                nonempty.push((name.clone(), norm_list(Some(values))));
            }
        }
    }
    let mut channel_names: Vec<String> = nonempty.iter().map(|(n, _)| n.clone()).collect();
    channel_names.sort();
    for i in 0..channel_names.len() {
        for j in i + 1..channel_names.len() {
            let left = nonempty.iter().find(|(n, _)| n == &channel_names[i]).unwrap();
            let right = nonempty.iter().find(|(n, _)| n == &channel_names[j]).unwrap();
            let mut shared: Vec<String> = left.1.iter().filter(|x| right.1.contains(x)).cloned().collect();
            shared.sort();
            shared.dedup();
            if !shared.is_empty() {
                violations.push(violation(
                    "O",
                    "CHANNEL_REDUNDANCY",
                    Value::List(vec![
                        Value::Str(channel_names[i].clone()),
                        Value::Str(channel_names[j].clone()),
                        Value::List(shared.into_iter().map(Value::Str).collect()),
                    ]),
                    "Move one channel into counterpoint, mutation, or silence.",
                ));
            }
        }
    }
    let site_len = sites.as_list().map(|v| v.len()).unwrap_or(0);
    if site_len > 2 {
        violations.push(violation("U", "CONVERGENCE_OVERLOAD", Value::List(vec![Value::Int(site_len as i64)]), "Reduce to one primary convergence site and at most one distinct secondary site."));
    }
    if let Some(ss) = sites.as_list() {
        for site in ss {
            let flen = site.get("functions").and_then(|v| v.as_list()).map(|v| v.len()).unwrap_or(0);
            if flen < 2 {
                violations.push(violation(
                    "O",
                    "WEAK_CONVERGENCE",
                    Value::List(vec![site.get("site_id").cloned().unwrap_or(Value::Null)]),
                    "Require at least two independently legible functions at the site.",
                ));
            }
        }
    }
    if let Some(cs) = cultural.as_list() {
        for source in cs {
            if source.get_str("boundary").trim().is_empty() {
                violations.push(violation(
                    "S",
                    "CULTURAL_SOURCE_WITHOUT_BOUNDARY",
                    Value::List(vec![source.get("source").cloned().unwrap_or(Value::Null)]),
                    "Record what may transfer and what surface or equivalence is prohibited.",
                ));
            }
        }
    }
    let terms = ["true meaning", "correct interpretation", "definitely symbolizes", "proves that"];
    if let Some(cl) = claims.as_list() {
        for claim in cl {
            let lowered = match claim {
                Value::Str(s) => s.to_lowercase(),
                _ => String::new(),
            };
            if terms.iter().any(|t| lowered.contains(t)) {
                violations.push(violation(
                    "W",
                    "PREMATURE_CLOSURE",
                    Value::List(vec![claim.clone()]),
                    "Rewrite as observable evidence and preserve interpretive openness.",
                ));
            }
        }
    }
    let status = if violations.is_empty() { "PASS" } else { "FAIL" };
    Value::Map(vec![
        ("audit_version".into(), Value::Str("1.0.0".into())),
        ("status".into(), Value::Str(status.into())),
        ("violation_count".into(), Value::Int(violations.len() as i64)),
        ("violations".into(), Value::List(violations)),
        ("dimensions".into(), Value::Map(vec![
            ("causal_actions".into(), Value::Int(action_len as i64)),
            ("motifs".into(), Value::Int(motifs.as_list().map(|v| v.len()).unwrap_or(0) as i64)),
            ("active_channels".into(), Value::Int(nonempty.len() as i64)),
            ("convergence_sites".into(), Value::Int(site_len as i64)),
            ("cultural_sources".into(), Value::Int(cultural.as_list().map(|v| v.len()).unwrap_or(0) as i64)),
        ])),
    ])
}

fn main() {
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        println!("usage: audit_symbolic_structure.py [-h] --input INPUT [--output OUTPUT]");
        return;
    }
    let input = match flag_value(&args, "--input") {
        Some(v) => v,
        None => {
            eprintln!("usage: audit_symbolic_structure.py [-h] --input INPUT [--output OUTPUT]");
            eprintln!("audit_symbolic_structure.py: error: the following arguments are required: --input");
            std::process::exit(2);
        }
    };
    let packet = load_mapping_file(&input).unwrap_or(Value::Map(vec![]));
    let result = audit(&packet);
    let rendered = dumps_indent2(&result);
    if let Some(out) = flag_value(&args, "--output") {
        let _ = write_text(&out, &rendered);
    }
    println!("{rendered}");
    let ok = result.get_str("status") == "PASS";
    std::process::exit(if ok { 0 } else { 1 });
}
