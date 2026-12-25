include!("../common.rs");

fn sequence_shot_name(shot: &Value, index: i64) -> String {
    if shot.as_map().is_some() {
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

fn duration(raw: Option<&Value>) -> Option<f64> {
    match raw {
        Some(Value::Bool(_)) | None | Some(Value::Null) => None,
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        Some(Value::Str(s)) => s.trim().parse().ok(),
        _ => None,
    }
}

fn norm(value: Option<&Value>) -> String {
    match value {
        Some(Value::List(items)) => {
            let mut parts: Vec<String> = items.iter().map(dumps_sorted).collect();
            parts.sort();
            parts.join("\n")
        }
        Some(v) if v.truthy() => dumps_sorted(v),
        _ => dumps_sorted(&Value::List(vec![])),
    }
}

fn diverging(base: Option<&Value>, later: Option<&Value>) -> Vec<String> {
    let empty = Value::Map(vec![]);
    let first = base.filter(|v| v.as_map().is_some()).unwrap_or(&empty);
    let second = later.filter(|v| v.as_map().is_some()).unwrap_or(&empty);
    let mut keys = Vec::new();
    if let Some(m) = first.as_map() {
        for (k, _) in m {
            if !keys.contains(k) {
                keys.push(k.clone());
            }
        }
    }
    if let Some(m) = second.as_map() {
        for (k, _) in m {
            if !keys.contains(k) {
                keys.push(k.clone());
            }
        }
    }
    keys.sort();
    keys.into_iter().filter(|k| norm(first.get(k)) != norm(second.get(k))).collect()
}

fn main() {
    let args = args();
    if args.len() == 1 {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    if call == "sequence_shot_name" {
        let index = match payload.get("index") {
            Some(Value::Int(n)) => *n,
            _ => 0,
        };
        println!("{}", sequence_shot_name(payload.get("shot").unwrap_or(&Value::Null), index));
        return;
    }
    if call != "combine" {
        return;
    }
    let shots = payload.get("shots").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let packets = payload.get("packets").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let mut combined = Value::Map(vec![]);
    let mut first_name = String::new();
    let mut frames: Vec<(i64, Value)> = Vec::new();
    let mut longest: Option<f64> = None;
    for (index, shot) in shots.iter().enumerate() {
        let name = sequence_shot_name(shot, index as i64);
        if shot.as_map().is_none() {
            eprintln!("sequence shot {name} is not adaptable: shot must be an object");
            std::process::exit(1);
        }
        let packet = packets.get(index).cloned().unwrap_or(Value::Map(vec![]));
        let raw_frames = packet.get("frames").and_then(|v| v.as_list()).cloned().unwrap_or_default();
        let usable: Vec<Value> = raw_frames.into_iter().filter(|f| f.as_map().is_some()).collect();
        if usable.is_empty() {
            eprintln!("sequence shot {name} is not adaptable: no prompt");
            std::process::exit(1);
        }
        for frame in &usable {
            let prompt = frame.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
            if prompt.trim().is_empty() || prompt == "NOT_COMPUTABLE" {
                eprintln!("sequence shot {name} is not adaptable: no prompt");
                std::process::exit(1);
            }
        }
        for frame in usable {
            frames.push((index as i64, frame));
        }
        if index == 0 {
            combined = packet.clone();
            first_name = name;
        } else {
            let keys = diverging(combined.get("shared_constraints"), packet.get("shared_constraints"));
            if !keys.is_empty() {
                eprintln!(
                    "sequence shot {name} is not adaptable: shared constraints {} differ from shot {first_name}; adapt these shots separately",
                    keys.join(", ")
                );
                std::process::exit(1);
            }
        }
        if let Some(seconds) = duration(shot.get("duration_seconds")) {
            if longest.map(|v| seconds > v).unwrap_or(true) {
                longest = Some(seconds);
            }
        }
    }
    let mut seen = Vec::new();
    let mut unique = Vec::new();
    for (index, frame) in frames {
        let mut copy = frame.as_map().cloned().unwrap_or_default();
        let mut fid = py_str(frame.get("frame_id").unwrap_or(&Value::Null));
        if seen.contains(&fid) {
            fid = format!("{fid}-{index}");
        }
        seen.push(fid.clone());
        map_set(&mut copy, "frame_id", Value::Str(fid));
        unique.push(Value::Map(copy));
    }
    if let Value::Map(map) = &mut combined {
        map_set(map, "frames", Value::List(unique));
        map.retain(|(k, _)| k != "duration_seconds");
    }
    let longest_v = longest.map(Value::Float).unwrap_or(Value::Null);
    println!("{}", dumps_indent2(&Value::List(vec![combined, longest_v])));
}
