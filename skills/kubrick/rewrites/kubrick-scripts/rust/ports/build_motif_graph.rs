include!("../common.rs");

fn py_field(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "None".into(),
        Some(other) => py_str(other),
    }
}

fn strings_of(v: &Value) -> Vec<String> {
    match v {
        Value::Str(s) => vec![s.clone()],
        Value::List(items) => {
            let mut out = Vec::new();
            for item in items {
                out.extend(strings_of(item));
            }
            out
        }
        _ => vec![],
    }
}

fn normalize_phrase(text: &str) -> String {
    text.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn leakage_findings(layers: &Value) -> Vec<String> {
    let keys = ["layout_geometry", "semantics_function", "attributes_states"];
    let mut owners: Vec<(String, Vec<String>)> = Vec::new();
    for key in keys {
        let mut seen = Vec::<String>::new();
        let empty = Value::List(vec![]);
        for raw in strings_of(layers.get(key).unwrap_or(&empty)) {
            let phrase = normalize_phrase(&raw);
            if phrase.split(' ').count() < 2 || seen.iter().any(|s| s == &phrase) {
                continue;
            }
            seen.push(phrase.clone());
            if let Some(slot) = owners.iter_mut().find(|(p, _)| p == &phrase) {
                slot.1.push(key.to_string());
            } else {
                owners.push((phrase, vec![key.to_string()]));
            }
        }
    }
    owners.sort_by(|a, b| a.0.cmp(&b.0));
    let mut findings = Vec::new();
    for (phrase, used) in owners {
        if used.len() < 2 {
            continue;
        }
        for i in 0..used.len() {
            for j in i + 1..used.len() {
                findings.push(format!(
                    "attribute leakage detected across disentangled layers: phrase '{}' is repeated in {} and {}",
                    phrase, used[i], used[j]
                ));
            }
        }
    }
    findings
}

fn tokens(v: &Value) -> Vec<String> {
    let text = dumps_sorted(v).to_lowercase();
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(cur.clone());
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn carried(spec: &Value) -> Vec<(String, Value)> {
    let keys = ["character_locks", "production_constraints", "aspect_ratio", "characters", "props"];
    let mut out = Vec::new();
    for key in keys {
        if let Some(value) = spec.get(key) {
            let empty = matches!(value, Value::Null)
                || matches!(value, Value::Str(s) if s.is_empty())
                || matches!(value, Value::List(v) if v.is_empty());
            if !empty {
                out.push((key.to_string(), value.clone()));
            }
        }
    }
    if !out.iter().any(|(k, _)| k == "aspect_ratio") {
        if let Some(Value::Str(alias)) = spec.get("aspectRatio") {
            if !alias.trim().is_empty() {
                out.push(("aspect_ratio".into(), Value::Str(alias.trim().to_string())));
            }
        }
    }
    out
}

fn get_or(map: &Value, key: &str, fallback: Value) -> Value {
    map.get(key).cloned().unwrap_or(fallback)
}

fn build(spec: &Value) -> Value {
    let empty = Value::Map(vec![]);
    let intent = spec.get("symbolic_intent").unwrap_or(&empty);
    let observed = spec.get("observed_forms").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let mut nodes = Vec::new();
    for (i, x) in observed.iter().enumerate() {
        let form = if x.get("observed_form").is_some() {
            x.get("observed_form").cloned().unwrap()
        } else {
            get_or(x, "form", Value::Str(String::new()))
        };
        let target = if x.get("target_state").is_some() {
            x.get("target_state").cloned().unwrap()
        } else {
            get_or(intent, "desired_state_change", Value::Str("transformed".into()))
        };
        nodes.push(Value::Map(vec![
            ("id".into(), get_or(x, "id", Value::Str(format!("node_{}", i + 1)))),
            ("kind".into(), get_or(x, "kind", Value::Str("motif".into()))),
            ("observed_form".into(), form),
            ("initial_state".into(), get_or(x, "initial_state", Value::Str("unresolved".into()))),
            ("target_state".into(), target),
            ("provenance_label".into(), get_or(x, "provenance_label", Value::Str("OBSERVED".into()))),
            ("lexicon_links".into(), get_or(x, "lexicon_links", Value::List(vec![]))),
            ("pattern_links".into(), get_or(x, "pattern_links", Value::List(vec![]))),
        ]));
    }
    let mut edges = Vec::new();
    if let Some(Value::List(rels)) = spec.get("relations") {
        for r in rels {
            let pressure = match r.get("pressure") {
                Some(Value::Float(n)) => *n,
                Some(Value::Int(n)) => *n as f64,
                Some(Value::Str(s)) => s.parse().unwrap_or(0.5),
                _ => 0.5,
            };
            edges.push(Value::Map(vec![
                ("source".into(), r.get("source").cloned().unwrap_or(Value::Null)),
                ("target".into(), r.get("target").cloned().unwrap_or(Value::Null)),
                ("relation".into(), get_or(r, "relation", Value::Str("opposes".into()))),
                ("pressure".into(), Value::Float(pressure)),
                ("transformation".into(), get_or(r, "transformation", Value::Str("relation changes under pressure".into()))),
            ]));
        }
    }
    let layers = spec.get("layers").cloned().unwrap_or_else(|| Value::Map(vec![
        ("layout_geometry".into(), Value::List(vec![])),
        ("semantics_function".into(), Value::List(vec![])),
        ("attributes_states".into(), Value::List(vec![])),
    ]));
    let mut graph = vec![
        ("schema_version".into(), Value::Str("1.1.0".into())),
        ("graph_id".into(), get_or(spec, "graph_id", Value::Str("kubrick-graph".into()))),
        ("intent".into(), Value::Map(vec![
            ("dramatic_function".into(), get_or(intent, "dramatic_function", Value::Str("transform".into()))),
            ("emotional_force".into(), get_or(intent, "emotional_force", Value::Str("pressure".into()))),
            ("desired_state_change".into(), get_or(intent, "desired_state_change", Value::Str("transformed".into()))),
        ])),
        ("nodes".into(), Value::List(nodes.clone())),
        ("edges".into(), Value::List(edges.clone())),
        ("layers".into(), layers.clone()),
        ("convergence_sites".into(), get_or(spec, "convergence_sites", Value::List(vec![]))),
        ("residue".into(), get_or(spec, "residue", Value::List(vec![]))),
        ("surface_output".into(), get_or(spec, "surface_output", Value::Map(vec![
            ("audience_prompt".into(), Value::Str(String::new())),
            ("geometry".into(), Value::List(vec![])),
            ("light".into(), Value::List(vec![])),
            ("material".into(), Value::List(vec![])),
            ("state_differentials".into(), Value::List(vec![])),
            ("convergence".into(), Value::List(vec![])),
            ("residue".into(), Value::List(vec![])),
        ]))),
        ("validation".into(), Value::Map(vec![])),
    ];
    for (k, v) in carried(spec) {
        map_set(&mut graph, &k, v);
    }
    let sites = match graph.iter().find(|(k, _)| k == "convergence_sites") {
        Some((_, Value::List(v))) => v.clone(),
        _ => vec![],
    };
    let mut errors = Vec::new();
    let mut unknown = Vec::new();
    let node_ids: Vec<String> = nodes.iter().map(|n| py_field(n.get("id"))).collect();
    // node ids that are missing print as None in Python only if .get returns None; present ids are strings.
    let node_id_vals: Vec<Value> = nodes.iter().map(|n| n.get("id").cloned().unwrap_or(Value::Null)).collect();
    for (i, e) in edges.iter().enumerate() {
        let source = e.get("source").cloned().unwrap_or(Value::Null);
        let target = e.get("target").cloned().unwrap_or(Value::Null);
        if !node_id_vals.iter().any(|id| id == &source) {
            unknown.push(format!("edge[{i}].source:{}", py_field(Some(&source))));
        }
        if !node_id_vals.iter().any(|id| id == &target) {
            unknown.push(format!("edge[{i}].target:{}", py_field(Some(&target))));
        }
    }
    for s in &sites {
        if let Some(Value::List(ids)) = s.get("node_ids") {
            for n in ids {
                if !node_id_vals.iter().any(|id| id == n) {
                    unknown.push(format!("site:{}.node:{}", py_field(s.get("site_id")), py_field(Some(n))));
                }
            }
        }
        if let Some(Value::List(eids)) = s.get("edge_ids") {
            for e in eids {
                let ok = match e {
                    Value::Int(n) => *n >= 0 && (*n as usize) < edges.len(),
                    _ => false,
                };
                if !ok {
                    unknown.push(format!("site:{}.edge:{}", py_field(s.get("site_id")), py_field(Some(e))));
                }
            }
        } else if s.get("edge_ids").is_none() {
            // Python .get("edge_ids", []) yields []
        }
    }
    let _ = node_ids;
    if !unknown.is_empty() {
        errors.push("unknown graph references".to_string());
    }
    if !(1..=2).contains(&sites.len()) {
        errors.push("exactly one or two convergence sites are required".into());
    }
    for s in &sites {
        let mut node_set = Vec::new();
        if let Some(Value::List(ids)) = s.get("node_ids") {
            for n in ids {
                let key = py_field(Some(n));
                if !node_set.contains(&key) {
                    node_set.push(key);
                }
            }
        }
        let edge_len = s.get("edge_ids").and_then(|v| v.as_list()).map(|v| {
            let mut uniq = Vec::new();
            for e in v {
                let key = py_field(Some(e));
                if !uniq.contains(&key) { uniq.push(key); }
            }
            uniq.len()
        }).unwrap_or(0);
        if node_set.len() < 2 || edge_len < 1 {
            errors.push(format!("convergence site {} lacks relational density", py_field(s.get("site_id"))));
        }
    }
    let leakage = leakage_findings(&layers);
    errors.extend(leakage.clone());
    let surface = graph.iter().find(|(k, _)| k == "surface_output").map(|(_, v)| v.clone()).unwrap_or(Value::Map(vec![]));
    let named_set = ["nigredo","albedo","rubedo","athanor","rebis","ouroboros","sephirot","tarot","qabalah","kabbalah","hermetic","alchemy","alchemical","syzygy","egregore"];
    let mut named: Vec<String> = tokens(&surface).into_iter().filter(|t| named_set.contains(&t.as_str())).collect();
    named.sort();
    named.dedup();
    if !named.is_empty() {
        errors.push("named esoterica leaked into observable output".into());
    }
    let density = {
        let raw = edges.len() as f64 / (nodes.len().max(1) as f64);
        (raw * 10000.0).round() / 10000.0
    };
    if density < 0.5 {
        errors.push("graph edge density below 0.5".into());
    }
    let status = if errors.is_empty() { "VALID" } else { "INVALID" };
    map_set(&mut graph, "validation", Value::Map(vec![
        ("attribute_leakage".into(), Value::List(leakage.into_iter().map(Value::Str).collect())),
        ("convergence_density".into(), Value::Float(density)),
        ("named_esoterica_surface".into(), Value::List(named.into_iter().map(Value::Str).collect())),
        ("unknown_references".into(), Value::List(unknown.into_iter().map(Value::Str).collect())),
        ("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())),
        ("status".into(), Value::Str(status.into())),
    ]));
    Value::Map(graph)
}

fn missing_input_traceback(path: &str) -> String {
    let root = skill_root();
    let script = root.join("scripts/build_motif_graph.py");
    let module = root.join("src/kubrick/corpus/build_motif_graph.py");
    let loader = root.join("src/kubrick/runtime/structured_io.py");
    let pathlib = std::process::Command::new("python3")
        .args(["-c", "import pathlib; print(pathlib.__file__)"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "/usr/lib/python3.12/pathlib.py".into());
    format!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    runpy.run_module(\"kubrick.corpus.build_motif_graph\", run_name=\"__main__\")\n  File \"<frozen runpy>\", line 229, in run_module\n  File \"<frozen runpy>\", line 88, in _run_code\n  File \"{}\", line 69, in <module>\n    if __name__==\"__main__\":main()\n                            ^^^^^^\n  File \"{}\", line 65, in main\n    p=argparse.ArgumentParser();p.add_argument(\"--input\",required=True);p.add_argument(\"--output\");a=p.parse_args();g=build(load(Path(a.input)));out=yaml.safe_dump(g,sort_keys=False)\n                                                                                                                            ^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line 15, in load_mapping\n    text = file_path.read_text(encoding=\"utf-8\")\n           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{pathlib}\", line 1029, in read_text\n    with self.open(mode='r', encoding=encoding, errors=errors) as f:\n         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{pathlib}\", line 1015, in open\n    return io.open(self, mode, buffering, encoding, errors, newline)\n           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\nFileNotFoundError: [Errno 2] No such file or directory: '{path}'\n",
        script.display(),
        module.display(),
        module.display(),
        loader.display(),
    )
}

fn main() {
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        println!("usage: build_motif_graph.py [-h] --input INPUT [--output OUTPUT]");
        println!();
        println!("options:");
        println!("  -h, --help       show this help message and exit");
        println!("  --input INPUT");
        println!("  --output OUTPUT");
        return;
    }
    let input = match flag_value(&args, "--input") {
        Some(v) => v,
        None => {
            eprintln!("usage: build_motif_graph.py [-h] --input INPUT [--output OUTPUT]");
            eprintln!("build_motif_graph.py: error: the following arguments are required: --input");
            std::process::exit(2);
        }
    };
    if !Path::new(&input).is_file() {
        eprint!("{}", missing_input_traceback(&input));
        std::process::exit(1);
    }
    let spec = load_mapping_file(&input).unwrap_or(Value::Map(vec![]));
    let graph = build(&spec);
    let text = yaml_safe_dump(&graph);
    if let Some(out) = flag_value(&args, "--output") {
        let _ = write_text(&out, &text);
    } else {
        print!("{text}");
        println!();
    }
    let ok = graph.get("validation").map(|v| v.get_str("status") == "VALID").unwrap_or(false);
    std::process::exit(if ok { 0 } else { 1 });
}
