include!("../common.rs");

fn main() {
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        println!("usage: build_visual_correction_packet.py [-h] --report REPORT [--adapter-packet ADAPTER_PACKET] [--output OUTPUT]");
        return;
    }
    let report_path = match flag_value(&args, "--report") {
        Some(v) => v,
        None => {
            eprintln!("usage: build_visual_correction_packet.py [-h] --report REPORT [--adapter-packet ADAPTER_PACKET] [--output OUTPUT]");
            eprintln!("build_visual_correction_packet.py: error: the following arguments are required: --report");
            std::process::exit(2);
        }
    };
    let report = load_mapping_file(&report_path).unwrap_or(Value::Map(vec![]));
    let adapter = if let Some(p) = flag_value(&args, "--adapter-packet") {
        load_mapping_file(&p).unwrap_or(Value::Map(vec![]))
    } else {
        Value::Map(vec![])
    };
    let mut errors = Vec::new();
    if report.get_str("overall_status") == "NOT_COMPUTABLE" {
        errors.push(Value::Str("fidelity report is NOT_COMPUTABLE".into()));
    }
    let graph_id = report.get("source_graph_id").cloned().unwrap_or(Value::Null);
    if adapter.as_map().map(|m| !m.is_empty()).unwrap_or(false)
        && adapter.get("source_graph_id") != Some(&graph_id)
    {
        errors.push(Value::Str("adapter and fidelity graph identities differ".into()));
    }
    let empty = Value::Map(vec![]);
    let correction = report.get("correction_packet").unwrap_or(&empty);
    let result = Value::Map(vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("source_graph_id".into(), graph_id),
        ("frame_id".into(), report.get("frame_id").cloned().unwrap_or(Value::Null)),
        ("preserve".into(), correction.get("preserve").cloned().unwrap_or(Value::List(vec![]))),
        ("change".into(), correction.get("change").cloned().unwrap_or(Value::List(vec![]))),
        ("prohibit".into(), correction.get("prohibit").cloned().unwrap_or(Value::List(vec![]))),
        ("provider".into(), Value::Str(if adapter.get("provider").is_some() { adapter.get_str("provider") } else { "generic".into() })),
        ("source_adapter_id".into(), adapter.get("adapter_id").cloned().unwrap_or(Value::Null)),
        ("instruction".into(), Value::Str("Regenerate the same frame identity. Preserve all listed invariants; change only listed mismatches; obey all prohibitions.".into())),
        ("validation".into(), Value::Map(vec![
            ("status".into(), Value::Str(if errors.is_empty() { "VALID".into() } else { "INVALID".into() })),
            ("errors".into(), Value::List(errors.clone())),
        ])),
    ]);
    let text = yaml_safe_dump(&result);
    if let Some(out) = flag_value(&args, "--output") {
        let _ = write_text(&out, &text);
    } else {
        print!("{text}");
        println!();
    }
    std::process::exit(if errors.is_empty() { 0 } else { 1 });
}
