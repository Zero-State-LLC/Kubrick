include!("../common.rs");

fn sequence_shot_name(shot: &Value, index: i64) -> String {
    if let Some(map) = shot.as_map() {
        let _ = map;
        for key in ["shot_id", "frame_id", "id"] {
            if let Some(Value::Str(s)) = shot.get(key) {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
        }
    }
    format!("index-{index}")
}

fn main() {
    let args = args();
    if args.len() == 1 { return; }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "null".into());
    let payload = parse_json(&raw).unwrap_or(Value::Null);
    let index = match payload.get("index") { Some(Value::Int(n)) => *n, _ => 0 };
    let shot = payload.get("shot").cloned().unwrap_or(Value::Null);
    println!("{}", sequence_shot_name(&shot, index));
}
