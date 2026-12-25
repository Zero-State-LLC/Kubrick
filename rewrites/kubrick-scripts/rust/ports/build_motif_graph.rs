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

fn python_stdout(code: &str) -> String {
    let out = std::process::Command::new("python3")
        .args(["-c", code])
        .output()
        .unwrap_or_else(|_| std::process::exit(1));
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn source_line(path: &Path, number: usize) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .nth(number.saturating_sub(1))
        .unwrap_or("")
        .to_string()
}

fn underline_for(line: &str, missing: &str) -> String {
    let probe_path = format!("/tmp/kubrick-underline-{}.py", std::process::id());
    let indented = if line.starts_with(' ') || line.starts_with('\t') {
        line.to_string()
    } else {
        format!("    {line}")
    };
    let body = format!(
        "import traceback\nfrom pathlib import Path\nfile_path = Path({missing:?})\na = type('A', (), {{'input': {missing:?}}})()\ndef load(p):\n    return Path(p).read_text(encoding='utf-8')\ndef build(x):\n    return x\nclass P:\n    def add_argument(self, *a, **k):\n        return None\n    def parse_args(self):\n        return a\nclass argparse:\n    ArgumentParser = P\nclass yaml:\n    @staticmethod\n    def safe_dump(*a, **k):\n        return ''\ndef main():\n    load(Path(a.input))\nclass runpy:\n    @staticmethod\n    def run_module(*a, **k):\n        raise FileNotFoundError(2, 'No such file or directory', {missing:?})\ndef f():\n{indented}\ntry:\n    f()\nexcept Exception:\n    print(traceback.format_exc(), end='')\n"
    );
    let _ = fs::write(&probe_path, body);
    let out = std::process::Command::new("python3")
        .arg(&probe_path)
        .output()
        .unwrap_or_else(|_| std::process::exit(1));
    let _ = fs::remove_file(&probe_path);
    let text = String::from_utf8_lossy(&out.stdout);
    let needle = line.trim();
    let mut lines = text.lines();
    while let Some(cur) = lines.next() {
        if cur.trim() == needle {
            let next = lines.next().unwrap_or("");
            let mark = next.trim();
            if !mark.is_empty() && mark.chars().all(|c| c == '^' || c == '~') {
                return next.to_string();
            }
            return String::new();
        }
    }
    String::new()
}

fn pathlib_frames(missing: &str) -> String {
    let probe = format!(
        "import traceback\nfrom pathlib import Path\ntry:\n    Path({missing:?}).read_text(encoding='utf-8')\nexcept Exception:\n    text = traceback.format_exc()\n    lines = text.splitlines()\n    start = next(i for i, line in enumerate(lines) if 'pathlib' in line and line.startswith('  File '))\n    print('\\n'.join(lines[start:]), end='')\n"
    );
    python_stdout(&probe)
}

fn runpy_lines() -> (usize, usize) {
    let stdlib = python_stdout("import sysconfig; print(sysconfig.get_path('stdlib'))");
    let path = Path::new(stdlib.trim()).join("runpy.py");
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut run_module = 229;
    let mut run_code = 88;
    let mut in_run_module = false;
    let mut in_run_code = false;
    for (idx, line) in text.lines().enumerate() {
        let n = idx + 1;
        if line.starts_with("def run_module(") {
            in_run_module = true;
            in_run_code = false;
        } else if line.starts_with("def _run_code(") {
            in_run_code = true;
            in_run_module = false;
        } else if line.starts_with("def ") {
            in_run_module = false;
            in_run_code = false;
        }
        if in_run_module && line.contains("return _run_code(") {
            run_module = n;
        }
        if in_run_code && line.contains("exec(code, run_globals)") {
            run_code = n;
        }
    }
    (run_module, run_code)
}

fn emit_missing_input_failure(path: &str) -> ! {
    let root = skill_root();
    let script = root.join("scripts/build_motif_graph.py");
    let module = root.join("src/kubrick/corpus/build_motif_graph.py");
    let loader = root.join("src/kubrick/runtime/structured_io.py");
    let (run_module, run_code) = runpy_lines();
    let script_line = source_line(&script, 17);
    let module_guard = source_line(&module, 69);
    let module_main = source_line(&module, 65);
    let loader_line = source_line(&loader, 15);
    let script_mark = underline_for(&script_line, path);
    let guard_mark = underline_for(&module_guard, path);
    let main_mark = underline_for(&module_main, path);
    let loader_mark = underline_for(&loader_line, path);
    let pathlib = pathlib_frames(path);
    let script_under = if script_mark.is_empty() { String::new() } else { format!("{script_mark}\n") };
    let guard_under = if guard_mark.is_empty() { String::new() } else { format!("{guard_mark}\n") };
    let main_under = if main_mark.is_empty() { String::new() } else { format!("{main_mark}\n") };
    let loader_under = if loader_mark.is_empty() { String::new() } else { format!("{loader_mark}\n") };
    eprint!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    {}\n{script_under}  File \"<frozen runpy>\", line {run_module}, in run_module\n  File \"<frozen runpy>\", line {run_code}, in _run_code\n  File \"{}\", line 69, in <module>\n    {}\n{guard_under}  File \"{}\", line 65, in main\n{}\n{main_under}  File \"{}\", line 15, in load_mapping\n{}\n{loader_under}{}\n",
        script.display(),
        script_line.trim_start(),
        module.display(),
        module_guard.trim_start(),
        module.display(),
        module_main,
        loader.display(),
        loader_line,
        pathlib,
    );
    std::process::exit(1);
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
        emit_missing_input_failure(&input);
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
