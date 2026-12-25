include!("../common.rs");

fn list_or_empty(v: Option<&Value>) -> Value {
    match v {
        Some(Value::List(items)) => Value::List(items.clone()),
        _ => Value::List(vec![]),
    }
}

fn map_or_empty(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Map(items)) => Value::Map(items.clone()),
        _ => Value::Map(vec![]),
    }
}

fn main() {
    let args = args();
    let input = flag_value(&args, "--input").unwrap_or_default();
    let source = flag_value(&args, "--source-graph-id").unwrap_or_default();
    let frame = flag_value(&args, "--frame-id").unwrap_or_default();
    let observer = flag_value(&args, "--observer").unwrap_or_else(|| "human".into());
    let method = flag_value(&args, "--method").unwrap_or_else(|| "manual".into());
    let model = flag_value(&args, "--model").map(Value::Str).unwrap_or(Value::Null);
    let confidence = flag_value(&args, "--confidence").and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.0);
    let output = flag_value(&args, "--output").unwrap_or_default();
    if input.is_empty() || source.is_empty() || frame.is_empty() || output.is_empty() {
        eprintln!("usage: normalize_visual_observation.py [-h] --input INPUT --source-graph-id SOURCE_GRAPH_ID --frame-id FRAME_ID [--observer OBSERVER] [--method {{manual,generic-json,grok-vision}}] [--model MODEL] [--confidence CONFIDENCE] --output OUTPUT");
        std::process::exit(2);
    }
    let raw = load_mapping_file(&input).unwrap_or(Value::Map(vec![]));
    let observed = raw.get("observed").unwrap_or(&raw);
    let normalized = Value::Map(vec![
        ("geometry".into(), list_or_empty(observed.get("geometry"))),
        ("node_states".into(), map_or_empty(observed.get("node_states").or_else(|| observed.get("states")))),
        ("motif_ownership".into(), map_or_empty(observed.get("motif_ownership").or_else(|| observed.get("ownership")))),
        ("object_states".into(), map_or_empty(observed.get("object_states").or_else(|| observed.get("objects")))),
        ("light_states".into(), map_or_empty(observed.get("light_states").or_else(|| observed.get("lighting")))),
        ("material_states".into(), map_or_empty(observed.get("material_states").or_else(|| observed.get("materials")))),
        ("residue".into(), list_or_empty(observed.get("residue"))),
        ("convergence_sites".into(), list_or_empty(observed.get("convergence_sites").or_else(|| observed.get("convergence")))),
    ]);
    let conf = confidence.max(0.0).min(1.0);
    let conf_val = if conf == 0.0 { Value::Int(0) } else if conf == 1.0 { Value::Int(1) } else { Value::Float(conf) };
    let mut payload = vec![
        ("schema_version".into(), Value::Str("1.0.0".into())),
        ("source_graph_id".into(), Value::Str(source)),
        ("frame_id".into(), Value::Str(frame)),
        ("observed".into(), normalized),
        ("confidence".into(), conf_val),
        ("ambiguities".into(), list_or_empty(raw.get("ambiguities"))),
        ("provenance".into(), Value::Map(vec![
            ("observer".into(), Value::Str(observer)),
            ("method".into(), Value::Str(method)),
            ("model".into(), model),
        ])),
    ];
    let tmp = Value::Map(payload.clone());
    let digest = sha256_hex(dumps_sorted(&tmp).as_bytes());
    payload.push(("observation_id".into(), Value::Str(digest[..16].to_string())));
    // Python hashes json.dumps(payload, sort_keys=True) BEFORE adding observation_id
    let text = yaml_safe_dump(&Value::Map(payload));
    let _ = write_text(&output, &text);
    print!("{text}");
    println!();
}
