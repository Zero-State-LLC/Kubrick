include!("../common.rs");
include!("../path_safety.rs");
include!("../yaml_print.rs");

fn help_text() -> &'static str {
    "usage: closed_loop_visual_qa.py [-h] --expected EXPECTED --observation-input\n                                OBSERVATION_INPUT --source-graph-id\n                                SOURCE_GRAPH_ID --frame-id FRAME_ID\n                                [--observer OBSERVER]\n                                [--method {manual,generic-json,grok-vision}]\n                                [--confidence CONFIDENCE]\n                                [--previous-report PREVIOUS_REPORT]\n                                [--iteration ITERATION] --out OUT\n\noptions:\n  -h, --help            show this help message and exit\n  --expected EXPECTED   storyboard state or expected frame YAML/JSON\n  --observation-input OBSERVATION_INPUT\n                        raw or structured observation\n  --source-graph-id SOURCE_GRAPH_ID\n  --frame-id FRAME_ID\n  --observer OBSERVER\n  --method {manual,generic-json,grok-vision}\n  --confidence CONFIDENCE\n  --previous-report PREVIOUS_REPORT\n                        prior fidelity report for iteration governance\n  --iteration ITERATION\n  --out OUT\n"
}

fn usage_text() -> &'static str {
    "usage: closed_loop_visual_qa.py [-h] --expected EXPECTED --observation-input\n                                OBSERVATION_INPUT --source-graph-id\n                                SOURCE_GRAPH_ID --frame-id FRAME_ID\n                                [--observer OBSERVER]\n                                [--method {manual,generic-json,grok-vision}]\n                                [--confidence CONFIDENCE]\n                                [--previous-report PREVIOUS_REPORT]\n                                [--iteration ITERATION] --out OUT\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("{}", usage_text());
    eprintln!("closed_loop_visual_qa.py: error: {message}");
    std::process::exit(2);
}

fn run_py(args: &[String]) -> (i32, String, String) {
    let output = std::process::Command::new("python3")
        .args(args)
        .current_dir(skill_root())
        .output();
    match output {
        Ok(out) => (
            out.status.code().unwrap_or(1),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ),
        Err(err) => (1, String::new(), err.to_string()),
    }
}

fn script(name: &str) -> String {
    skill_root().join("scripts").join(name).display().to_string()
}

fn write_yaml_file(path: &Path, data: &Value) {
    write_text_bounded(&path.display().to_string(), &pyyaml_dump(data), None).expect("write");
}

fn load_map(path: &Path) -> Value {
    let Ok(text) = fs::read_to_string(path) else { return Value::Map(vec![]) };
    if path.extension().and_then(|s| s.to_str()) == Some("json") {
        parse_json(&text).unwrap_or(Value::Map(vec![]))
    } else {
        parse_yaml(&text).unwrap_or(Value::Map(vec![]))
    }
}

fn differential(report: &Value) -> Value {
    let dims = report.get("dimensions").cloned().unwrap_or(Value::Map(vec![]));
    let mut separate = Vec::new();
    for name in ["geometry", "state", "residue", "convergence"] {
        let entry = dims.get(name).cloned().unwrap_or(Value::Map(vec![]));
        let evidence = entry.get("evidence").cloned().unwrap_or(Value::List(vec![]));
        separate.push((name.to_string(), Value::Map(vec![
            ("score".into(), entry.get("score").cloned().unwrap_or(Value::Null)),
            ("status".into(), entry.get("status").cloned().unwrap_or(Value::Null)),
            ("evidence".into(), evidence),
        ])));
    }
    let mut others = Vec::new();
    if let Some(items) = dims.as_map() {
        for (key, value) in items {
            if ["geometry", "state", "residue", "convergence"].contains(&key.as_str()) || value.as_map().is_none() {
                continue;
            }
            others.push((key.clone(), Value::Map(vec![
                ("score".into(), value.get("score").cloned().unwrap_or(Value::Null)),
                ("status".into(), value.get("status").cloned().unwrap_or(Value::Null)),
            ])));
        }
    }
    Value::Map(vec![
        ("geometry_fidelity".into(), separate[0].1.clone()),
        ("state_fidelity".into(), separate[1].1.clone()),
        ("residue_fidelity".into(), separate[2].1.clone()),
        ("convergence_fidelity".into(), separate[3].1.clone()),
        ("other_dimensions".into(), Value::Map(others)),
        ("aggregate_does_not_hide_critical".into(), Value::Bool(true)),
    ])
}

fn json_escape_ascii(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 || (c as u32) > 126 => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn dumps_python_sorted(v: &Value) -> String {
    // json.dumps(..., sort_keys=True, default=str) uses separators (", ", ": ")
    // and ensure_ascii=True.
    match v {
        Value::Map(items) => {
            let mut keys: Vec<_> = items.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            let mut out = String::from("{");
            for (i, (k, val)) in keys.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&json_escape_ascii(k));
                out.push_str(": ");
                out.push_str(&dumps_python_sorted(val));
            }
            out.push('}');
            out
        }
        Value::List(items) => {
            let mut out = String::from("[");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&dumps_python_sorted(item));
            }
            out.push(']');
            out
        }
        Value::Str(s) => json_escape_ascii(s),
        other => dump_json(other, 0, 0),
    }
}

fn receipt_id(receipt: &Value) -> String {
    let text = dumps_python_sorted(receipt);
    sha256_hex(text.as_bytes())[..16].to_string()
}

fn py_float_str(raw: &str) -> Result<String, String> {
    let parsed: f64 = raw.parse().map_err(|_| format!("argument --confidence: invalid float value: '{raw}'"))?;
    if parsed.is_nan() {
        return Ok("nan".into());
    }
    if parsed.is_infinite() {
        return Ok(if parsed.is_sign_negative() { "-inf".into() } else { "inf".into() });
    }
    let text = format!("{parsed}");
    if text.contains('.') || text.contains('e') || text.contains('E') {
        Ok(text)
    } else {
        Ok(format!("{text}.0"))
    }
}

fn py_int_str(raw: &str) -> Result<String, String> {
    let parsed: i64 = raw.parse().map_err(|_| format!("argument --iteration: invalid int value: '{raw}'"))?;
    Ok(parsed.to_string())
}

fn require_yaml() {
    let output = std::process::Command::new("python3")
        .args(["-c", "import yaml"])
        .output();
    let ok = matches!(output, Ok(ref out) if out.status.success());
    if !ok {
        eprintln!("pyyaml required");
        std::process::exit(1);
    }
}

fn main() {
    require_yaml();
    let argv = args();
    if flag_present(&argv, "-h") || flag_present(&argv, "--help") {
        print!("{}", help_text());
        return;
    }
    let mut expected = None;
    let mut observation = None;
    let mut graph = None;
    let mut frame = None;
    let mut observer = "human".to_string();
    let mut method = "manual".to_string();
    let mut confidence = "1.0".to_string();
    let mut previous = None;
    let mut iteration = "1".to_string();
    let mut out = None;
    let mut i = 1;
    while i < argv.len() {
        let arg = argv[i].clone();
        let need = |i: &mut usize, name: &str| {
            *i += 1;
            if *i >= argv.len() { usage_error(&format!("argument {name}: expected one argument")); }
            argv[*i].clone()
        };
        match arg.as_str() {
            "--expected" => expected = Some(need(&mut i, "--expected")),
            "--observation-input" => observation = Some(need(&mut i, "--observation-input")),
            "--source-graph-id" => graph = Some(need(&mut i, "--source-graph-id")),
            "--frame-id" => frame = Some(need(&mut i, "--frame-id")),
            "--observer" => observer = need(&mut i, "--observer"),
            "--method" => {
                method = need(&mut i, "--method");
                if !matches!(method.as_str(), "manual" | "generic-json" | "grok-vision") {
                    usage_error(&format!("argument --method: invalid choice: '{method}' (choose from 'manual', 'generic-json', 'grok-vision')"));
                }
            }
            "--confidence" => {
                let raw = need(&mut i, "--confidence");
                confidence = match py_float_str(&raw) {
                    Ok(text) => text,
                    Err(message) => usage_error(&message),
                };
            }
            "--previous-report" => previous = Some(need(&mut i, "--previous-report")),
            "--iteration" => {
                let raw = need(&mut i, "--iteration");
                iteration = match py_int_str(&raw) {
                    Ok(text) => text,
                    Err(message) => usage_error(&message),
                };
            }
            "--out" => out = Some(need(&mut i, "--out")),
            other => {
                let mut missing = Vec::new();
                if expected.is_none() { missing.push("--expected"); }
                if observation.is_none() { missing.push("--observation-input"); }
                if graph.is_none() { missing.push("--source-graph-id"); }
                if frame.is_none() { missing.push("--frame-id"); }
                if out.is_none() { missing.push("--out"); }
                if !missing.is_empty() {
                    usage_error(&format!("the following arguments are required: {}", missing.join(", ")));
                }
                usage_error(&format!("unrecognized arguments: {other}"));
            }
        }
        i += 1;
    }
    let mut missing = Vec::new();
    if expected.is_none() { missing.push("--expected"); }
    if observation.is_none() { missing.push("--observation-input"); }
    if graph.is_none() { missing.push("--source-graph-id"); }
    if frame.is_none() { missing.push("--frame-id"); }
    if out.is_none() { missing.push("--out"); }
    if !missing.is_empty() {
        usage_error(&format!("the following arguments are required: {}", missing.join(", ")));
    }
    let out_dir = PathBuf::from(out.unwrap());
    let _ = fs::create_dir_all(&out_dir);
    let observation_path = out_dir.join("visual-observation.yaml");
    let fidelity_path = out_dir.join("visual-fidelity-report.json");
    let correction_path = out_dir.join("visual-correction-packet.yaml");
    let loop_path = out_dir.join("closed-loop-qa-receipt.yaml");
    let (code, stdout, stderr) = run_py(&[
        script("normalize_visual_observation.py"),
        "--input".into(), observation.unwrap(),
        "--source-graph-id".into(), graph.clone().unwrap(),
        "--frame-id".into(), frame.clone().unwrap(),
        "--observer".into(), observer,
        "--method".into(), method,
        "--confidence".into(), confidence,
        "--output".into(), observation_path.display().to_string(),
    ]);
    if code != 0 {
        let err = if !stdout.is_empty() { stdout } else if !stderr.is_empty() { stderr } else { "normalize failed".into() };
        let receipt = Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("stage".into(), Value::Str("normalize".into())),
            ("errors".into(), Value::List(vec![Value::Str(err)])),
        ]);
        write_yaml_file(&loop_path, &receipt);
        print!("{}\n", pyyaml_dump(&receipt));
        std::process::exit(1);
    }
    let (_code, compare_out, _err) = run_py(&[
        script("compare_visual_observation.py"),
        "--expected".into(), expected.unwrap(),
        "--observation".into(), observation_path.display().to_string(),
        "--output".into(), fidelity_path.display().to_string(),
    ]);
    let mut report = if fidelity_path.exists() { load_map(&fidelity_path) } else { Value::Map(vec![]) };
    if report.as_map().map(|m| m.is_empty()).unwrap_or(true) && !compare_out.is_empty() {
        if let Ok(parsed) = parse_json(&compare_out) {
            report = parsed;
            let text = dumps_indent2(&report);
            let _ = write_text_bounded(&fidelity_path.display().to_string(), &text, None);
        }
    }
    if report.get("overall_status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        let receipt = Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("stage".into(), Value::Str("compare".into())),
            ("report".into(), report.clone()),
            ("differential".into(), if report.as_map().map(|m| !m.is_empty()).unwrap_or(false) { differential(&report) } else { Value::Map(vec![]) }),
            ("authority".into(), Value::Map(vec![("automatic_intent_change_allowed".into(), Value::Bool(false))])),
        ]);
        write_yaml_file(&loop_path, &receipt);
        print!("{}\n", pyyaml_dump(&receipt));
        std::process::exit(1);
    }
    let correction = report.get("correction_packet").cloned().unwrap_or(Value::Map(vec![
        ("preserve".into(), Value::List(vec![])),
        ("change".into(), Value::List(vec![])),
        ("prohibit".into(), Value::List(vec![])),
    ]));
    let correction_payload = Value::Map(vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("source_graph_id".into(), Value::Str(graph.clone().unwrap())),
        ("frame_id".into(), Value::Str(frame.clone().unwrap())),
        ("preserve".into(), correction.get("preserve").cloned().unwrap_or(Value::List(vec![]))),
        ("change".into(), correction.get("change").cloned().unwrap_or(Value::List(vec![]))),
        ("prohibit".into(), correction.get("prohibit").cloned().unwrap_or(Value::List(vec![]))),
        ("intent_policy".into(), Value::Map(vec![("canonical_symbolic_intent_mutable".into(), Value::Bool(false))])),
    ]);
    let builder = skill_root().join("scripts/build_visual_correction_packet.py");
    if builder.exists() {
        let (built, _, _) = run_py(&[
            script("build_visual_correction_packet.py"),
            "--report".into(), fidelity_path.display().to_string(),
            "--output".into(), correction_path.display().to_string(),
        ]);
        if built == 0 && correction_path.exists() {
            let _ = load_map(&correction_path);
        } else {
            write_yaml_file(&correction_path, &correction_payload);
        }
    } else {
        write_yaml_file(&correction_path, &correction_payload);
    }
    let mut governance = Value::Null;
    if let Some(previous) = previous {
        let gov_path = out_dir.join("correction-iteration-receipt.yaml");
        let (_gov, gov_out, _) = run_py(&[
            script("govern_correction_iteration.py"),
            "--previous".into(), previous,
            "--current".into(), fidelity_path.display().to_string(),
            "--iteration".into(), iteration,
            "--output".into(), gov_path.display().to_string(),
        ]);
        if gov_path.exists() {
            governance = load_map(&gov_path);
        } else if !gov_out.is_empty() {
            governance = parse_yaml(&gov_out).unwrap_or(Value::Map(vec![
                ("status".into(), Value::Str("UNKNOWN".into())),
                ("raw".into(), Value::Str(gov_out)),
            ]));
        }
    }
    let status = report.get("overall_status").and_then(|v| v.as_str()).unwrap_or("REVISE").to_string();
    let mut receipt = Value::Map(vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("status".into(), Value::Str(status.clone())),
        ("source_graph_id".into(), Value::Str(graph.unwrap())),
        ("frame_id".into(), Value::Str(frame.unwrap())),
        ("pipeline".into(), Value::List(vec![
            Value::Str("generate_or_observe".into()),
            Value::Str("vision_summary_or_normalize".into()),
            Value::Str("re_encode_observation".into()),
            Value::Str("differential_scoring".into()),
        ])),
        ("artifacts".into(), Value::Map(vec![
            ("observation".into(), Value::Str(observation_path.display().to_string())),
            ("fidelity_report".into(), Value::Str(fidelity_path.display().to_string())),
            ("correction_packet".into(), Value::Str(correction_path.display().to_string())),
            ("governance".into(), if matches!(governance, Value::Null) { Value::Null } else { Value::Str(out_dir.join("correction-iteration-receipt.yaml").display().to_string()) }),
        ])),
        ("differential".into(), differential(&report)),
        ("mismatches".into(), report.get("mismatches").cloned().unwrap_or(Value::List(vec![]))),
        ("governance".into(), governance),
        ("authority".into(), Value::Map(vec![
            ("state".into(), Value::Str("OBSERVATION".into())),
            ("canonical_symbolic_intent_mutable".into(), Value::Bool(false)),
            ("automatic_corpus_change_allowed".into(), Value::Bool(false)),
        ])),
    ]);
    let id = receipt_id(&receipt);
    if let Value::Map(map) = &mut receipt {
        map.push(("receipt_id".into(), Value::Str(id)));
    }
    write_yaml_file(&loop_path, &receipt);
    print!("{}\n", pyyaml_dump(&receipt));
    std::process::exit(if status == "PASS" { 0 } else { 1 });
}
