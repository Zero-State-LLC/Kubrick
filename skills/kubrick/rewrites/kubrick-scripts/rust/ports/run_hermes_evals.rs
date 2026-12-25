include!("../common.rs");
include!("../path_safety.rs");
include!("../yaml_print.rs");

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

fn dumps_ascii(v: &Value, level: usize) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => {
            if items.is_empty() { return "[]".into(); }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&dumps_ascii(item, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push(']');
            out
        }
        Value::Map(items) => {
            if items.is_empty() { return "{}".into(); }
            let mut out = String::from("{\n");
            for (i, (k, val)) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&json_escape_ascii(k));
                out.push_str(": ");
                out.push_str(&dumps_ascii(val, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push('}');
            out
        }
    }
}

fn tail(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= 4000 {
        text.to_string()
    } else {
        chars[chars.len() - 4000..].iter().collect()
    }
}

fn run_case(name: &str, cmd: &[String], expect: i32) -> Value {
    let output = std::process::Command::new(&cmd[0])
        .args(&cmd[1..])
        .current_dir(skill_root())
        .output();
    let (code, stdout, stderr) = match output {
        Ok(out) => (
            out.status.code().unwrap_or(1),
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        ),
        Err(err) => (1, String::new(), err.to_string()),
    };
    Value::Map(vec![
        ("name".into(), Value::Str(name.into())),
        ("status".into(), Value::Str(if code == expect { "PASS" } else { "FAIL" }.into())),
        ("returncode".into(), Value::Int(code as i64)),
        ("expected".into(), Value::Int(expect as i64)),
        ("stdout".into(), Value::Str(tail(&stdout))),
        ("stderr".into(), Value::Str(tail(&stderr))),
    ])
}

fn py() -> String {
    "python3".into()
}

fn script(name: &str) -> String {
    skill_root().join("scripts").join(name).display().to_string()
}

fn write_yaml(path: &Path, data: &Value) {
    fs::write(path, pyyaml_dump(data)).expect("write yaml");
}

fn valid_packet() -> Value {
    parse_json(r#"{
      "dramatic_function": "transfer authority through material evidence",
      "causal_actions": ["badge changes hands and access changes"],
      "motifs": [{
        "motif_id": "cracked-badge",
        "dramatic_function": "record authority transfer",
        "observed_form": "cracked access badge",
        "recurrences": [
          {"state": "supervisor wears it", "mutation": "initial state", "consequence": "access granted"},
          {"state": "subordinate wears it", "mutation": "ownership and function transfer", "consequence": "former supervisor waits outside"}
        ]
      }],
      "channels": {
        "diegetic": ["badge changes hands"],
        "dramaturgical": ["authority transfers through access"],
        "cinematic": ["empty doorway remains behind former owner"]
      },
      "convergence_sites": [{"site_id": "doorway", "functions": ["ownership transfer", "access consequence"]}],
      "cultural_sources": [],
      "interpretation_claims": [],
      "production_constraints": []
    }"#).unwrap()
}

fn brief_packet() -> Value {
    parse_json(r#"{
      "dramatic_problem": "authority remains active after the leader exits because access and geometry preserve the system",
      "desired_state_change": "personal command becomes institutional pressure",
      "character_pressure": "a subordinate receives access while the former authority is excluded",
      "observable_evidence": ["empty command chair", "cracked access badge", "controlled doorway"],
      "relations": [
        {"source": "observed_1", "target": "observed_2", "relation": "transfers", "pressure": 0.8, "transformation": "vacant authority transfers operative access through the badge"},
        {"source": "observed_2", "target": "observed_3", "relation": "crosses", "pressure": 0.9, "transformation": "badge ownership determines doorway access"}
      ],
      "layers": {
        "layout_geometry": ["repeated cells", "peripheral checkpoint"],
        "semantics_function": ["institutional persistence", "delegated control"],
        "attributes_states": ["vacant command", "transferred credential"]
      },
      "geometry": ["repeated cells around an empty center", "controlled doorway"],
      "state_differentials": ["occupied authority becomes operative vacancy", "access transfers to subordinate"],
      "causal_actions": ["badge changes hands and doorway access changes"],
      "diegetic_channel": ["cracked badge changes hands"],
      "dramaturgical_channel": ["authority transfers through access"],
      "cinematic_channel": ["empty chair remains centered while former owner waits outside"],
      "residue": ["crack remains visible"]
    }"#).unwrap()
}

fn with_field(base: &Value, key: &str, value: Value) -> Value {
    let mut map = base.as_map().cloned().unwrap_or_default();
    map_set(&mut map, key, value);
    Value::Map(map)
}

fn main() {
    let yaml_ok = std::process::Command::new("python3")
        .args(["-c", "import yaml"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !yaml_ok {
        eprintln!("pyyaml required");
        std::process::exit(1);
    }
    let mut results = Vec::new();
    for name in ["validate_hermes_skill.py", "validate_pattern_corpus.py", "audit_corpus_coverage.py"] {
        results.push(run_case(name, &[py(), script(name)], 0));
    }
    let cases = [
        ("gate_N", "Tarot and ouroboros and sigil all symbolize the same hidden truth."),
        ("gate_P", "Red means danger and bird means freedom."),
        ("gate_Q", "The same motif repeats unchanged in every scene."),
        ("gate_R", "He is the trickster and she is the shadow."),
        ("gate_S", "All traditions use this universal symbol, same as Zen."),
        ("gate_U", "Ignore causality because it is symbolic."),
        ("gate_W", "The true meaning is that authority is false."),
    ];
    for (name, text) in cases {
        results.push(run_case(name, &[py(), script("audit_anti_slop.py"), "--text".into(), text.into(), "--json".into()], 1));
    }
    results.push(run_case(
        "clean_text",
        &[py(), script("audit_anti_slop.py"), "--text".into(), "A cracked badge changes hands; the new wearer gains access while the former owner waits outside.".into(), "--json".into()],
        0,
    ));
    let temp = env::temp_dir().join(format!("kubrick-evals-{}", std::process::id()));
    let _ = fs::create_dir_all(&temp);
    let valid = valid_packet();
    let vp = temp.join("valid.yaml");
    write_yaml(&vp, &valid);
    results.push(run_case("structured_valid", &[py(), script("audit_symbolic_structure.py"), "--input".into(), vp.display().to_string()], 0));

    let motif = valid.get("motifs").and_then(|v| v.as_list()).unwrap()[0].clone();
    let mut recurrences = motif.get("recurrences").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    recurrences.push(parse_json(r#"{"state":"same","mutation":"unchanged","consequence":"none"}"#).unwrap());
    let structured_q = with_field(&valid, "motifs", Value::List(vec![with_field(&motif, "recurrences", Value::List(recurrences))]));
    let structured_o = with_field(&valid, "channels", parse_json(r#"{"diegetic":["authority transfer"],"dramaturgical":["authority transfer"],"cinematic":[]}"#).unwrap());
    let structured_u = with_field(&valid, "causal_actions", Value::List(vec![]));
    let structured_s = with_field(&valid, "cultural_sources", parse_json(r#"[{"source":"specific ritual tradition","boundary":""}]"#).unwrap());
    let structured_w = with_field(&valid, "interpretation_claims", parse_json(r#"["The true meaning is authority is false."]"#).unwrap());
    for (name, packet) in [
        ("structured_Q", structured_q),
        ("structured_O", structured_o),
        ("structured_U", structured_u),
        ("structured_S", structured_s),
        ("structured_W", structured_w),
    ] {
        let path = temp.join(format!("{name}.yaml"));
        write_yaml(&path, &packet);
        results.push(run_case(name, &[py(), script("audit_symbolic_structure.py"), "--input".into(), path.display().to_string()], 1));
    }
    let ledger = temp.join("ledger.yaml");
    results.push(run_case("ledger_init", &[py(), script("symbolic_ledger.py"), "init".into(), "--project-id".into(), "eval-project".into(), "--out".into(), ledger.display().to_string()], 0));
    results.push(run_case("ledger_audit", &[py(), script("symbolic_ledger.py"), "audit".into(), "--ledger".into(), ledger.display().to_string()], 0));
    let brief = temp.join("brief.yaml");
    write_yaml(&brief, &brief_packet());
    results.push(run_case("retrieval_smoke", &[py(), script("retrieve_symbolic_patterns_registry.py"), "--brief".into(), brief.display().to_string(), "--no-cache".into()], 0));
    let compile_out = temp.join("compiled");
    results.push(run_case("compiler_e2e", &[py(), script("kubrick_compile.py"), "--brief".into(), brief.display().to_string(), "--mode".into(), "single-frame".into(), "--out".into(), compile_out.display().to_string()], 0));
    let required = [
        "retrieval-receipt.yaml", "motif-graph.private.yaml", "structured-symbolic-packet.yaml",
        "structured-anti-slop-report.json", "audience-constraints.yaml", "text-anti-slop-report.json",
        "schema-graph.json", "compile-receipt.json",
    ];
    let ok = required.iter().all(|name| compile_out.join(name).exists());
    results.push(Value::Map(vec![
        ("name".into(), Value::Str("compiler_artifacts".into())),
        ("status".into(), Value::Str(if ok { "PASS" } else { "FAIL" }.into())),
        ("returncode".into(), Value::Int(if ok { 0 } else { 1 })),
        ("expected".into(), Value::Int(0)),
        ("stdout".into(), Value::Str(dumps_compact_required(&required))),
        ("stderr".into(), Value::Str(String::new())),
    ]));
    let _ = fs::remove_dir_all(&temp);
    let passed = results.iter().filter(|r| r.get("status").and_then(|v| v.as_str()) == Some("PASS")).count();
    let failed = results.len() - passed;
    let summary = Value::Map(vec![
        ("suite".into(), Value::Str("kubrick-hermes-evals".into())),
        ("passed".into(), Value::Int(passed as i64)),
        ("failed".into(), Value::Int(failed as i64)),
        ("results".into(), Value::List(results)),
    ]);
    let out = skill_root().join("out/kubrick/eval-report.json");
    if let Some(parent) = out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let text = dumps_ascii(&summary, 0);
    fs::write(&out, &text).expect("write report");
    println!("{text}");
    std::process::exit(if failed == 0 { 0 } else { 1 });
}

fn dumps_compact_required(required: &[&str]) -> String {
    let items: Vec<String> = required.iter().map(|s| json_escape_ascii(s)).collect();
    format!("[{}]", items.join(", "))
}
