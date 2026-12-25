include!("../common.rs");

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(v) = frame.get(key) {
        if !matches!(v, Value::Null) {
            return Some(v);
        }
    }
    if let Some(params) = frame.get("provider_parameters") {
        if let Some(v) = params.get(key) {
            if !matches!(v, Value::Null) {
                return Some(v);
            }
        }
    }
    None
}

fn frame_id(frame: &Value, index: usize) -> String {
    if let Some(Value::Str(s)) = frame.get("frame_id") {
        if !s.trim().is_empty() {
            return s.trim().to_string();
        }
    }
    format!("frame-{index:03}")
}

fn shot_name(frame: &Value, index: usize) -> String {
    if let Some(v) = frame_field(frame, "shot_id") {
        if let Value::Str(s) = v {
            if !s.trim().is_empty() {
                return s.trim().to_string();
            }
        }
    }
    frame_id(frame, index)
}

fn chain_source(frame: &Value) -> Option<String> {
    if let Some(Value::Map(_)) = frame_field(frame, "join") {
        if let Some(Value::Str(s)) = frame_field(frame, "join").and_then(|j| j.get("chain_from")) {
            if !s.trim().is_empty() {
                return Some(s.trim().to_string());
            }
        }
    }
    None
}

fn as_number(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    }
}

fn format_seconds(value: f64) -> String {
    let s = format!("{value:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn grab(frame: &Value) -> (f64, String) {
    let spec = match frame_field(frame, "start_frame") {
        Some(Value::Map(_)) => frame_field(frame, "start_frame").cloned().unwrap(),
        _ => Value::Map(vec![]),
    };
    let mut at = as_number(spec.get("at_seconds"));
    if at.is_none() {
        if let Some(join) = frame_field(frame, "join") {
            if join.as_map().is_some() {
                at = as_number(join.get("at_seconds"));
            }
        }
    }
    let source = match spec.get("source_take") {
        Some(Value::Str(s)) if !s.trim().is_empty() => s.trim().to_string(),
        _ => "<source>".into(),
    };
    (at.unwrap_or(0.0), source)
}

fn asset_of(frame: &Value) -> Option<String> {
    match frame_field(frame, "start_frame") {
        Some(spec) if spec.as_map().is_some() => match spec.get("asset") {
            Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        },
        _ => None,
    }
}

fn warning(code: &str, shot: &str, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), Value::Str(shot.into())),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn start_warnings(frames: &[Value], provider: &str) -> Value {
    if provider.trim().to_lowercase() != "keyframe" {
        return Value::List(vec![]);
    }
    let mut found = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let index = offset + 1;
        if chain_source(frame).is_none() {
            continue;
        }
        let shot = frame_id(frame, index);
        let label = shot_name(frame, index);
        if asset_of(frame).is_none() {
            let (at, source) = grab(frame);
            let command = format!("ffmpeg -ss {} -i {source} -frames:v 1 {label}-start.png", format_seconds(at));
            found.push(warning(
                "START_FRAME_MISSING",
                &shot,
                &format!("BLOCKED_PRE_SPEND shot {label} has no start_frame.asset; {command}"),
                "verify the grab against the saved timestamp, not the UI label; Kubrick does not run ffmpeg",
            ));
            continue;
        }
        let verified = matches!(frame_field(frame, "start_frame").and_then(|s| s.get("verified")), Some(Value::Bool(true)));
        if !verified {
            found.push(warning(
                "START_FRAME_UNVERIFIED",
                &shot,
                &format!("shot {label} start_frame.asset is not verified"),
                "confirm the still matches the saved timestamp before spend",
            ));
        }
    }
    Value::List(found)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let call = flag_value(&args, "--call").unwrap_or_else(|| "start_warnings".into());
    if call == "format_seconds" {
        let n = match payload.get("value") { Some(Value::Float(v)) => *v, Some(Value::Int(v)) => *v as f64, _ => 0.0 };
        println!("{}", format_seconds(n));
        return;
    }
    if call == "stamp_asset" {
        let mut shot = payload.get("shot").cloned().unwrap_or(Value::Map(vec![]));
        let frame = payload.get("frame").cloned().unwrap_or(Value::Map(vec![]));
        if shot.get("startImage").and_then(|v| v.as_map()).is_some() {
            if let Some(asset) = asset_of(&frame) {
                if let Some(Value::Map(image)) = shot.get("startImage").cloned() {
                    let mut next = image;
                    map_set(&mut next, "asset", Value::Str(asset));
                    if let Value::Map(map) = &mut shot {
                        map_set(map, "startImage", Value::Map(next));
                    }
                }
            }
        }
        println!("{}", dumps_indent2(&shot));
        return;
    }
    let frames = payload.get("frames").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let provider = payload.get_str("provider");
    println!("{}", dumps_indent2(&start_warnings(&frames, &provider)));
}
