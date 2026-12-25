include!("../common.rs");

fn main() {
    let args = args();
    let grok_path = flag_value(&args, "--grok-packet").unwrap_or_default();
    let expected_path = flag_value(&args, "--expected-state").unwrap_or_default();
    let out = flag_value(&args, "--out").unwrap_or_default();
    if grok_path.is_empty() || expected_path.is_empty() || out.is_empty() {
        eprintln!("build_grok_review_bundle.py: error: missing required arguments");
        std::process::exit(2);
    }
    let grok = load_mapping_file(&grok_path).unwrap_or(Value::Map(vec![]));
    let expected = load_mapping_file(&expected_path).unwrap_or(Value::Map(vec![]));
    let empty = Value::Map(vec![]);
    if grok.get("validation").unwrap_or(&empty).get_str("status") != "VALID" {
        eprintln!("Grok packet is not VALID");
        std::process::exit(1);
    }
    let graph_id = grok.get_str("source_graph_id");
    if expected.get_str("graph_id") != graph_id {
        eprintln!("Grok packet and expected state graph identities differ");
        std::process::exit(1);
    }
    fs::create_dir_all(&out).ok();
    let grok_dest = format!("{out}/grok-imagine-prompt-packet.yaml");
    let expected_dest = format!("{out}/expected-frame-state.yaml");
    fs::copy(&grok_path, &grok_dest).ok();
    fs::copy(&expected_path, &expected_dest).ok();
    let mut templates = Vec::new();
    if let Some(Value::List(frames)) = expected.get("frames") {
        for frame in frames {
            let fid = frame.get_str("frame_id");
            let template = Value::Map(vec![
                ("schema_version".into(), Value::Str("1.0.0".into())),
                ("observation_id".into(), Value::Str("FILL_AFTER_REVIEW".into())),
                ("source_graph_id".into(), Value::Str(graph_id.clone())),
                ("frame_id".into(), frame.get("frame_id").cloned().unwrap_or(Value::Null)),
                ("observed".into(), Value::Map(vec![
                    ("geometry".into(), Value::List(vec![])),
                    ("node_states".into(), Value::Map(vec![])),
                    ("motif_ownership".into(), Value::Map(vec![])),
                    ("object_states".into(), Value::Map(vec![])),
                    ("light_states".into(), Value::Map(vec![])),
                    ("material_states".into(), Value::Map(vec![])),
                    ("residue".into(), Value::List(vec![])),
                    ("convergence_sites".into(), Value::List(vec![])),
                ])),
                ("confidence".into(), Value::Float(0.0)),
                ("ambiguities".into(), Value::List(vec![])),
                ("provenance".into(), Value::Map(vec![
                    ("observer".into(), Value::Str("operator".into())),
                    ("method".into(), Value::Str("manual".into())),
                    ("model".into(), Value::Null),
                ])),
            ]);
            let name = format!("{fid}-observation-template.yaml");
            let _ = write_text(&format!("{out}/{name}"), &yaml_safe_dump(&template));
            templates.push(Value::Str(name));
        }
    }
    let frame_count = expected.get("frames").and_then(|v| v.as_list()).map(|v| v.len()).unwrap_or(0);
    let manifest = Value::Map(vec![
        ("bundle_version".into(), Value::Str("1.0.0".into())),
        ("source_graph_id".into(), Value::Str(graph_id)),
        ("frame_count".into(), Value::Int(frame_count as i64)),
        ("generation_packet".into(), Value::Str("grok-imagine-prompt-packet.yaml".into())),
        ("expected_state".into(), Value::Str("expected-frame-state.yaml".into())),
        ("observation_templates".into(), Value::List(templates)),
        ("next_commands".into(), Value::List(vec![
            Value::Str("kubrick visual-compare --expected expected-frame-state.yaml --observation <filled-template> --output fidelity-report.json".into()),
            Value::Str("kubrick visual-correct --report fidelity-report.json --adapter-packet ../model-adapter-packet.yaml --output correction-packet.yaml".into()),
            Value::Str("kubrick correction-govern --current fidelity-report.json --iteration 1 --output iteration-receipt.yaml".into()),
        ])),
    ]);
    let text = yaml_safe_dump(&manifest);
    let _ = write_text(&format!("{out}/workflow-manifest.yaml"), &text);
    print!("{text}");
    println!();
}
