include!("../common.rs");

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(v) = frame.get(key) {
        if !matches!(v, Value::Null) {
            return Some(v);
        }
    }
    frame.get("provider_parameters").and_then(|p| p.get(key)).filter(|v| !matches!(v, Value::Null))
}

fn characters_of(document: &Value) -> Vec<(String, Value)> {
    match document.get("characters") {
        Some(Value::Map(items)) => items.iter().filter(|(_, v)| v.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn frame_id(frame: &Value, index: usize) -> String {
    match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => format!("frame-{index:03}"),
    }
}

fn screen_mode(frame: &Value) -> (String, Vec<String>) {
    for key in ["cast", "characters"] {
        if let Some(Value::List(items)) = frame_field(frame, key) {
            let names = items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            return (key.to_string(), names);
        }
    }
    ("absent".into(), vec![])
}

fn warning_row(code: &str, shot: Option<&str>, message: &str, recommendation: &str, character: Option<&str>) -> Value {
    let mut row = vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), shot.map(|s| Value::Str(s.into())).unwrap_or(Value::Null)),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ];
    if let Some(character) = character {
        row.push(("character".into(), Value::Str(character.into())));
    }
    Value::Map(row)
}

fn guide_sound(sound: &str, strategy: Option<&Value>) -> String {
    let strategy = strategy.and_then(|v| v.as_str()).unwrap_or("");
    if strategy != "external" && strategy != "muted_native" {
        return sound.to_string();
    }
    let note = "native audio is a guide track only";
    if sound.contains(note) {
        return sound.to_string();
    }
    format!("{sound}; {note}")
}

fn voice_of(spec: &Value) -> Value {
    match spec.get("voice") {
        Some(v @ Value::Map(_)) => v.clone(),
        _ => Value::Map(vec![]),
    }
}

fn lines_of(frame: &Value) -> Vec<Value> {
    let mut found = Vec::new();
    for key in ["speech_lines", "dialogue", "lines"] {
        match frame_field(frame, key) {
            Some(Value::Str(raw)) if !raw.trim().is_empty() => found.push(Value::Str(raw.trim().to_string())),
            Some(Value::List(items)) => found.extend(items.clone()),
            _ => {}
        }
    }
    found
}

fn spoken(line: &Value, character: &str) -> Option<String> {
    if let Value::Map(_) = line {
        let who = line.get("character").or_else(|| line.get("speaker")).map(py_str).unwrap_or_default();
        if who.to_lowercase() != character.to_lowercase() {
            return None;
        }
        let text = line.get("line").or_else(|| line.get("text")).map(py_str).unwrap_or_default();
        return Some(text.trim().to_string());
    }
    let Value::Str(raw) = line else { return None };
    let prefix = format!("{character}:");
    let stripped = raw.trim();
    if !stripped.to_lowercase().starts_with(&prefix.to_lowercase()) {
        return None;
    }
    Some(stripped[prefix.len()..].trim().to_string())
}

fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

fn seconds(frame: &Value) -> Option<f64> {
    match frame_field(frame, "duration_seconds") {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    }
}

fn text_items(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Some(Value::List(items)) => items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}

fn voice_idents(voice: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for key in ["library_id", "name"] {
        if let Some(Value::Str(value)) = voice.get(key) {
            if !value.trim().is_empty() {
                found.push(value.trim().to_string());
            }
        }
    }
    found
}

fn home_frame(name: &str, frames: &[Value]) -> Option<String> {
    for (index, frame) in frames.iter().enumerate() {
        let (_, present) = screen_mode(frame);
        if present.iter().any(|n| n == name) {
            return Some(frame_id(frame, index + 1));
        }
    }
    frames.first().map(|frame| frame_id(frame, 1))
}

fn voice_errors(document: &Value, frames: &[Value]) -> Vec<String> {
    let mut errors = Vec::new();
    for (name, spec) in characters_of(document) {
        let voice = voice_of(&spec);
        if matches!(voice.get("speaks"), Some(Value::Bool(false))) {
            for (index, frame) in frames.iter().enumerate() {
                let shot = frame_id(frame, index + 1);
                if lines_of(frame).iter().any(|line| spoken(line, &name).is_some()) {
                    errors.push(format!("VOICE_LOCK_VIOLATION: {name} on {shot} has speaks false and a speech line"));
                }
            }
        }
        let banned: Vec<String> = text_items(voice.get("never_clone_of")).into_iter().map(|s| s.to_lowercase()).collect();
        let matched: Vec<String> = voice_idents(&voice).into_iter().filter(|item| banned.iter().any(|b| b == &item.to_lowercase())).collect();
        if let Some(first) = matched.first() {
            let shot = home_frame(&name, frames);
            let where_ = shot.map(|s| format!(" on {s}")).unwrap_or_default();
            errors.push(format!("VOICE_LOCK_VIOLATION: {name}{where_} voice {first} matches never_clone_of"));
        }
    }
    errors
}

fn shown_seconds(seconds: Option<f64>) -> String {
    match seconds {
        None => "a missing duration".into(),
        Some(n) if n.fract() == 0.0 => format!("{n:.1}s"),
        Some(n) => format!("{n}s"),
    }
}

fn dialogue_warnings(document: &Value, frames: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    for (name, spec) in characters_of(document) {
        let voice = voice_of(&spec);
        let cap = match voice.get("max_words") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        };
        for (index, frame) in frames.iter().enumerate() {
            let shot = frame_id(frame, index + 1);
            for line in lines_of(frame) {
                let Some(spoken) = spoken(&line, &name) else { continue };
                let count = words(&spoken);
                let secs = seconds(frame);
                let over = count > 0 && secs.map(|s| s <= 0.0 || (count as f64) / s > 2.5).unwrap_or(false);
                if over || cap.map(|c| count as i64 > c).unwrap_or(false) {
                    found.push(warning_row(
                        "DIALOGUE_TOO_LONG",
                        Some(&shot),
                        &format!("{name} on {shot} has {count} words in {}, above 2.5 words per second", shown_seconds(secs)),
                        "shorten the line or lengthen the beat",
                        Some(&name),
                    ));
                }
            }
        }
    }
    found
}

fn feature_lines(raw: Option<&Value>) -> Vec<String> {
    let Some(Value::List(items)) = raw else { return vec![] };
    let mut lines = Vec::new();
    for item in items {
        let Some(Value::Str(feature)) = item.get("feature") else { continue };
        let Some(Value::Str(side)) = item.get("figure_side") else { continue };
        if feature.trim().is_empty() || (side != "left" && side != "right") {
            continue;
        }
        let viewer = if side == "right" { "left" } else { "right" };
        lines.push(format!("{} on the figure's {side} (viewer's {viewer}); never swap sides", feature.trim()));
    }
    lines
}

fn asymmetry_lines(document: &Value, frame: &Value) -> Vec<String> {
    let (mode, present) = screen_mode(frame);
    if mode == "absent" || (mode == "cast" && present.is_empty()) {
        return vec![];
    }
    let chars = characters_of(document);
    let mut lines = Vec::new();
    for name in present {
        if let Some((_, spec)) = chars.iter().find(|(n, _)| n == &name) {
            lines.extend(feature_lines(spec.get("asymmetry")));
        }
    }
    lines
}

fn side_map(frame: &Value) -> Vec<(String, String)> {
    match frame_field(frame, "screen_side") {
        Some(Value::Map(items)) => items.iter().map(|(k, v)| (k.clone(), py_str(v))).collect(),
        _ => vec![],
    }
}

fn screen_warnings(frames: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    let mut previous: Option<(Value, String)> = None;
    for (index, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, index + 1);
        if let Some((earlier, earlier_id)) = &previous {
            let axis = matches!(frame.get("axis_change"), Some(Value::Bool(true)))
                || matches!(frame_field(frame, "axis_change"), Some(Value::Bool(true)));
            if !axis {
                let before = side_map(earlier);
                let after = side_map(frame);
                for (name, side) in before {
                    let Some((_, other)) = after.iter().find(|(n, _)| n == &name) else { continue };
                    if (side != "left" && side != "right") || (other != "left" && other != "right") || side == *other {
                        continue;
                    }
                    found.push(warning_row(
                        "SCREEN_DIRECTION_FLIP",
                        Some(&shot),
                        &format!("{name} screen side flips from {side} on {earlier_id} to {other} on {shot}"),
                        "set axis_change true on the later frame or keep the side",
                        Some(&name),
                    ));
                }
            }
        }
        previous = Some((frame.clone(), shot));
    }
    found
}

fn ref_id(refer: &Value) -> String {
    for key in ["path", "mediaObjectId", "id"] {
        if let Some(Value::Str(value)) = refer.get(key) {
            if !value.trim().is_empty() {
                return value.trim().to_string();
            }
        }
    }
    "reference".into()
}

fn mirrored_list(raw: Option<&Value>) -> Vec<String> {
    let Some(Value::List(items)) = raw else { return vec![] };
    items.iter().filter(|refer| refer.as_map().is_some() && matches!(refer.get("mirrored"), Some(Value::Bool(true)))).map(ref_id).collect()
}

fn mirror_warnings(document: &Value) -> Vec<Value> {
    let mut ids = Vec::new();
    for (_, spec) in characters_of(document) {
        ids.extend(mirrored_list(spec.get("references")));
    }
    if let Some(location) = document.get("location") {
        if location.as_map().is_some() {
            ids.extend(mirrored_list(location.get("references")));
        }
    }
    ids.extend(mirrored_list(document.get("references")));
    let mut seen = Vec::new();
    let mut found = Vec::new();
    for ident in ids {
        if seen.iter().any(|s| s == &ident) {
            continue;
        }
        seen.push(ident.clone());
        found.push(warning_row(
            "MIRRORED_REFERENCE",
            None,
            &format!("reference {ident} is mirrored; sides in the image are inverted"),
            "treat the sides as swapped in this image, or supply an unmirrored reference",
            None,
        ));
    }
    found
}

fn lint(document: &Value, frames: &[Value]) -> Value {
    let mut warnings = dialogue_warnings(document, frames);
    warnings.extend(screen_warnings(frames));
    warnings.extend(mirror_warnings(document));
    Value::List(vec![
        Value::List(warnings),
        Value::List(voice_errors(document, frames).into_iter().map(Value::Str).collect()),
    ])
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let document = payload.get("document").cloned().unwrap_or(Value::Map(vec![]));
    let frames = match payload.get("frames") {
        Some(Value::List(items)) => items.clone(),
        _ => match document.get("frames") {
            Some(Value::List(items)) => items.clone(),
            _ => vec![],
        },
    };
    let result = match call.as_str() {
        "guide_sound" => Value::Str(guide_sound(&payload.get_str("sound"), payload.get("strategy"))),
        "asymmetry_lines" => Value::List(asymmetry_lines(&document, payload.get("frame").unwrap_or(&Value::Map(vec![]))).into_iter().map(Value::Str).collect()),
        "lint" => lint(&document, &frames),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
