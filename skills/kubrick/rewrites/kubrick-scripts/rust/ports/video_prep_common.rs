include!("../common.rs");
include!("../schema.rs");
include!("../path_safety.rs");
include!("../caps_lookup.rs");
include!("../retime_core.rs");
include!("../prep_core.rs");
include!("../yaml_print.rs");

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let result = match call.as_str() {
        "closed" => closed(&payload.get_str("action"), &payload.get_str("code"), &payload.get_str("message")),
        "timeline" => match timeline(payload.get("plan").unwrap_or(&Value::Null)) {
            Ok(rows) => Value::List(rows),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        },
        "frame_label_matches" => Value::Bool(frame_label_matches(payload.get("frame").unwrap_or(&Value::Null), payload.get("shot").unwrap_or(&Value::Null))),
        "frames_of" => Value::List(frames_of(payload.get("document").unwrap_or(&Value::Null))),
        "prepare" => {
            let takes: Vec<String> = match payload.get("take") {
                Some(Value::List(items)) => items.iter().map(py_str).collect(),
                _ => vec![],
            };
            match prepare(
                &payload.get_str("input"),
                &payload.get_str("provider"),
                payload.get("takes").and_then(|v| v.as_str()),
                &takes,
                matches!(payload.get("accept"), Some(Value::Bool(true))),
            ) {
                Ok((document, plan)) => Value::List(vec![document, plan]),
                Err(closed_payload) => closed_payload,
            }
        }
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
