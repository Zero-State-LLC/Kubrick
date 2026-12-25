use crate::value::{as_float_loose, as_text, Value};

pub fn frame_id(frame: &Value, index: i32) -> String {
    let raw = frame.get("frame_id").and_then(|v| v.as_str()).unwrap_or("");
    if !raw.trim().is_empty() {
        return raw.trim().to_string();
    }
    format!("frame-{:03}", index)
}

pub fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(v) = frame.get(key) {
        if !v.is_null() {
            return Some(v);
        }
    }
    if let Some(Value::Object(_)) = frame.get("provider_parameters") {
        if let Some(v) = frame.get("provider_parameters").and_then(|p| p.get(key)) {
            if !v.is_null() {
                return Some(v);
            }
        }
    }
    None
}

pub fn shot_name(frame: &Value, index: i32) -> String {
    if let Some(Value::Str(s)) = frame_field(frame, "shot_id") {
        if !s.trim().is_empty() {
            return s.trim().to_string();
        }
    }
    frame_id(frame, index)
}

pub fn shot_labels(frame: &Value, index: i32) -> Vec<String> {
    let mut labels = vec![frame_id(frame, index)];
    if let Some(Value::Str(s)) = frame_field(frame, "shot_id") {
        if !s.trim().is_empty() {
            labels.push(s.trim().to_string());
        }
    }
    labels
}

pub fn frames_of(document: &Value) -> Vec<Value> {
    match document.get("frames") {
        Some(Value::Array(items)) => items.iter().filter(|x| x.is_object()).cloned().collect(),
        _ => Vec::new(),
    }
}

pub fn planned_duration(frame: &Value) -> f64 {
    for key in ["duration_seconds", "durationSeconds", "duration"] {
        if let Some(n) = as_float_loose(frame_field(frame, key)) {
            return n;
        }
    }
    8.0
}

pub fn chain_source(frame: &Value) -> Option<String> {
    if let Some(Value::Object(_)) = frame_field(frame, "join") {
        if let Some(Value::Str(s)) = frame_field(frame, "join").and_then(|j| j.get("chain_from")) {
            if !s.trim().is_empty() {
                return Some(s.trim().to_string());
            }
        }
    }
    None
}

pub fn warning(code: &str, shot: Option<&str>, message: &str, recommendation: &str) -> Value {
    let mut row = Value::object();
    row.set("code", Value::str(code));
    row.set(
        "shot",
        match shot {
            Some(s) => Value::str(s),
            None => Value::Null,
        },
    );
    row.set("message", Value::str(message));
    row.set("recommendation", Value::str(recommendation));
    row
}

pub fn characters_of(document: &Value) -> Vec<(String, Value)> {
    match document.get("characters") {
        Some(Value::Object(items)) => items
            .iter()
            .filter(|(_, v)| v.is_object())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

pub fn duration_warnings(frames: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        let index = (i + 1) as i32;
        let keys = ["duration_seconds", "durationSeconds", "duration"];
        if keys
            .iter()
            .any(|k| as_float_loose(frame_field(frame, k)).is_some())
        {
            continue;
        }
        let shot = frame_id(frame, index);
        let text = format!(
            "shot {} has no duration; using {}s",
            shot,
            planned_duration(frame)
        );
        found.push(warning(
            "DURATION_MISSING",
            Some(&shot),
            &text,
            "set duration_seconds on the frame",
        ));
    }
    found
}

pub fn opens_with_exit(frame: &Value) -> bool {
    if let Some(Value::Str(s)) = frame_field(frame, "opens_with") {
        let f = s.trim().to_ascii_lowercase();
        if ["exit", "exits", "walks out", "leaves frame"].contains(&f.as_str()) {
            return true;
        }
    }
    let mut leading = String::new();
    for key in ["action", "prompt"] {
        if let Some(Value::Str(s)) = frame_field(frame, key) {
            if !s.trim().is_empty() {
                leading = s.split(';').next().unwrap_or("").to_string();
                break;
            }
        }
    }
    let folded = leading.to_ascii_lowercase();
    if folded.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "exits") {
        return true;
    }
    ["walks out", "walk out", "leaves frame", "leave frame"]
        .iter()
        .any(|p| folded.contains(p))
}

pub fn as_text_field(frame: &Value, key: &str) -> String {
    as_text(frame.get(key))
}
