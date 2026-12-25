include!("../common.rs");

fn text_items(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Some(Value::List(items)) => items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(v) = frame.get(key) {
        if !matches!(v, Value::Null) {
            return Some(v);
        }
    }
    frame.get("provider_parameters").and_then(|p| p.get(key)).filter(|v| !matches!(v, Value::Null))
}

fn frame_id(frame: &Value, index: usize) -> String {
    match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => format!("frame-{index:03}"),
    }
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

fn word_at(text: &str, start: usize, len: usize) -> bool {
    let bytes = text.as_bytes();
    let before = start == 0 || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
    let end = start + len;
    let after = end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_');
    before && after
}

fn has_word(text: &str, word: &str) -> bool {
    let folded = text.to_lowercase();
    let needle = word.to_lowercase();
    if needle.is_empty() {
        return false;
    }
    let mut i = 0;
    while i + needle.len() <= folded.len() {
        if folded.is_char_boundary(i) && folded[i..].starts_with(&needle) && word_at(&folded, i, needle.len()) {
            return true;
        }
        i += 1;
    }
    false
}

fn blob(frame: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["action", "prompt"] {
        if let Some(Value::Str(value)) = frame_field(frame, key) {
            if !value.trim().is_empty() {
                parts.push(value.clone());
            }
        }
    }
    parts.join(" ")
}

fn mapping<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    frame_field(frame, key).filter(|v| v.as_map().is_some())
}

fn norm_size(value: &str) -> String {
    value.to_lowercase().replace('_', " ").replace('-', " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn flatten(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) => vec![s.clone()],
        Some(Value::Map(items)) => items.iter().flat_map(|(_, v)| flatten(Some(v))).collect(),
        Some(Value::List(items)) => items.iter().flat_map(|v| flatten(Some(v))).collect(),
        _ => vec![],
    }
}

fn names(frame: Option<&Value>) -> Option<Vec<String>> {
    let frame = frame?;
    match frame_field(frame, "characters") {
        Some(Value::List(items)) => Some(items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()),
        _ => None,
    }
}

fn prior<'a>(source: &str, frames: &'a [Value]) -> Option<&'a Value> {
    frames.iter().enumerate().find(|(i, item)| frame_id(item, i + 1) == source).map(|(_, item)| item)
}

fn removes(frame: &Value, frames: &[Value]) -> bool {
    let Some(source) = chain_source(frame) else { return false };
    let Some(current) = names(Some(frame)) else { return false };
    let Some(before) = names(prior(&source, frames)) else { return false };
    if before.is_empty() {
        return false;
    }
    current.len() < before.len() || before.iter().any(|name| !current.iter().any(|c| c == name))
}

fn verb(text: &str, verbs: &[Value]) -> bool {
    verbs.iter().any(|item| {
        let token = py_str(item).trim().to_string();
        !token.is_empty() && has_word(text, &token)
    })
}

fn close_size(frame: &Value) -> bool {
    let Some(camera) = mapping(frame, "camera") else { return false };
    let Some(Value::Str(size)) = camera.get("size") else { return false };
    if size.trim().is_empty() {
        return false;
    }
    let token = norm_size(size);
    ["ecu", "xcu", "cu", "close", "close up", "closeup", "extreme close up"].iter().any(|s| *s == token)
        || token.contains("close up")
        || token.contains("extreme close")
}

fn close_phrase(text: &str) -> bool {
    let folded = text.to_lowercase();
    if has_word(&folded, "ecu") || has_word(&folded, "xcu") || has_word(&folded, "closeup") {
        return true;
    }
    let bytes = folded.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let at_boundary = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if at_boundary && folded[i..].starts_with("extreme") {
            let rest = folded[i + 7..].trim_start();
            if rest.starts_with("close") {
                let after = rest[5..].trim_start_matches(|c: char| c.is_whitespace() || c == '-');
                if after.starts_with("up") && word_at_end(after, 2) {
                    return true;
                }
            }
        }
        if at_boundary && folded[i..].starts_with("close") {
            let rest = &folded[i + 5..];
            let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '-');
            if trimmed.starts_with("up") && word_at_end(trimmed, 2) {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn word_at_end(text: &str, len: usize) -> bool {
    text.len() == len || !(text.as_bytes()[len].is_ascii_alphanumeric() || text.as_bytes()[len] == b'_')
}

fn close_framing(frame: &Value) -> bool {
    close_phrase(&blob(frame)) || close_size(frame)
}

fn dim_practical(frame: &Value) -> bool {
    let text = flatten(frame_field(frame, "light_states")).join(" ");
    has_word(&text, "dim") && (has_word(&text, "practical") || has_word(&text, "practicals"))
}

fn startle(frame: &Value) -> bool {
    let text = match frame_field(frame, "action") {
        Some(Value::Str(s)) => s.clone(),
        _ => String::new(),
    };
    ["startle", "startles", "startled", "startling", "jump", "jumps", "jumped", "jumping"]
        .iter()
        .any(|w| has_word(&text, w))
}

fn snap_token(text: &str) -> bool {
    let folded = text.to_lowercase();
    let bytes = folded.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !(i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')) {
            i += 1;
            continue;
        }
        let rest = &folded[i..];
        for prefix in ["snap", "whip"] {
            if !rest.starts_with(prefix) {
                continue;
            }
            let mut tail = &rest[prefix.len()..];
            if tail.starts_with(' ') || tail.starts_with('-') {
                tail = &tail[1..];
            }
            if tail.starts_with("pan") && word_at_end(tail, 3) {
                return true;
            }
        }
        for word in ["snaps", "snap", "whips", "whip", "whipped", "whipping"] {
            if rest.starts_with(word) && word_at_end(rest, word.len()) {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn snap_move_text(text: &str) -> bool {
    let folded = text.to_lowercase();
    let bytes = folded.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !(i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')) {
            i += 1;
            continue;
        }
        let rest = &folded[i..];
        if rest.starts_with("camera") && word_at_end(rest, 6) {
            let after = rest[6..].trim_start();
            for word in ["snaps", "snap", "whips", "whip", "snapped", "whipped"] {
                if after.starts_with(word) && word_at_end(after, word.len()) {
                    return true;
                }
            }
        }
        for prefix in ["snap", "whip"] {
            if !rest.starts_with(prefix) {
                continue;
            }
            let mut tail = &rest[prefix.len()..];
            for suffix in ["s", "ped", "ping"] {
                if tail.starts_with(suffix) {
                    tail = &tail[suffix.len()..];
                    break;
                }
            }
            if tail.starts_with(' ') || tail.starts_with('-') {
                tail = &tail[1..];
            }
            for move_word in ["pans", "pan", "panned", "panning", "tilts", "tilt", "zooms", "zoom"] {
                if tail.starts_with(move_word) && word_at_end(tail, move_word.len()) {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn snap_whip(frame: &Value) -> bool {
    if let Some(Value::Str(action)) = frame_field(frame, "action") {
        if snap_move_text(action) {
            return true;
        }
    }
    let Some(camera) = mapping(frame, "camera") else { return false };
    matches!(camera.get("move"), Some(Value::Str(mv)) if snap_token(mv))
}

fn flicker_word(text: &str) -> bool {
    if ["flicker", "flickers", "flickering"].iter().any(|w| has_word(text, w)) {
        return true;
    }
    let folded = text.to_lowercase();
    let bytes = folded.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')) && folded[i..].starts_with("black") {
            let rest = &folded[i + 5..];
            let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '-');
            if trimmed.starts_with("out") && word_at_end(trimmed, 3) {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn explicit_flicker(frame: &Value) -> bool {
    if flicker_word(&blob(frame)) {
        return true;
    }
    text_items(frame_field(frame, "apply_techniques")).iter().any(|item| {
        let folded = item.to_lowercase();
        folded.contains("flicker") || folded.contains("blackout") || folded.contains("black-out")
    })
}

fn keep_names(frame: &Value, document: Option<&Value>) -> Vec<String> {
    let mut found = text_items(frame_field(frame, "keep"));
    if let Some(document) = document {
        found.extend(text_items(document.get("keep")));
    }
    let mut ordered = Vec::new();
    for name in found {
        if !ordered.iter().any(|n| n == &name) {
            ordered.push(name);
        }
    }
    ordered
}

fn cleared_keep_names(frame: &Value, frames: &[Value], document: Option<&Value>) -> Vec<String> {
    let keep = keep_names(frame, document);
    if keep.is_empty() || !explicit_flicker(frame) {
        return vec![];
    }
    let Some(current) = names(Some(frame)) else { return vec![] };
    let before = chain_source(frame).and_then(|source| names(prior(&source, frames)));
    if let Some(before) = before {
        keep.into_iter().filter(|name| before.iter().any(|b| b == name) && !current.iter().any(|c| c == name)).collect()
    } else {
        keep.into_iter().filter(|name| !current.iter().any(|c| c == name)).collect()
    }
}

fn extended_hits(kind: &str, document: &Value, frames: &[Value]) -> Option<Value> {
    let hits: Vec<(usize, Option<String>)> = match kind {
        "close_framing" => frames.iter().enumerate().filter(|(_, f)| close_framing(f)).map(|(i, _)| (i, None)).collect(),
        "dim_practical" => frames.iter().enumerate().filter(|(_, f)| dim_practical(f)).map(|(i, _)| (i, None)).collect(),
        "startle_action" => frames.iter().enumerate().filter(|(_, f)| startle(f)).map(|(i, _)| (i, None)).collect(),
        "chained_snap" => frames.iter().enumerate().filter(|(_, f)| chain_source(f).is_some() && snap_whip(f)).map(|(i, _)| (i, None)).collect(),
        "flicker_keep" => {
            let mut found = Vec::new();
            for (index, frame) in frames.iter().enumerate() {
                for name in cleared_keep_names(frame, frames, Some(document)) {
                    found.push((index, Some(name)));
                }
            }
            found
        }
        _ => return None,
    };
    Some(Value::List(hits.into_iter().map(|(i, name)| {
        Value::List(vec![Value::Int(i as i64), name.map(Value::Str).unwrap_or(Value::Null)])
    }).collect()))
}

fn peak_token(value: &str) -> bool {
    let token = value.to_lowercase().replace('_', " ").replace('-', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    ["sound peak", "bass peak", "audio peak", "peak"].iter().any(|t| *t == token)
}

fn sound_peak(frame: &Value) -> bool {
    let text = blob(frame).to_lowercase();
    for kind in ["sound", "bass", "audio"] {
        if let Some(at) = text.find(kind) {
            if word_at(&text, at, kind.len()) {
                let rest = text[at + kind.len()..].trim_start();
                if rest.starts_with("peak") || rest.starts_with("peaks") {
                    let len = if rest.starts_with("peaks") { 5 } else { 4 };
                    if word_at_end(rest, len) {
                        return true;
                    }
                }
            }
        }
    }
    match frame_field(frame, "cut") {
        Some(Value::Str(raw)) => peak_token(raw),
        Some(Value::Map(_)) => {
            let raw = frame_field(frame, "cut").unwrap();
            ["on", "sync", "at", "cue"].iter().any(|key| matches!(raw.get(key), Some(Value::Str(v)) if peak_token(v)))
        }
        _ => false,
    }
}

fn as_degrees(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Bool(_)) | None | Some(Value::Null) => None,
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        Some(Value::Str(text)) => {
            let text = text.trim();
            if !text.is_empty() && text.chars().all(|c| c.is_ascii_digit() || c == '.') && text.matches('.').count() <= 1 && text.parse::<f64>().is_ok() && !text.starts_with('.') && !text.ends_with('.') {
                return text.parse().ok();
            }
            degrees_in(text)
        }
        _ => None,
    }
}

fn degrees_in(text: &str) -> Option<f64> {
    let folded = text.to_lowercase();
    let bytes = folded.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let number = &folded[start..i];
            let rest = folded[i..].trim_start();
            if rest.starts_with("degrees") || rest.starts_with("degree") || rest.starts_with('°') {
                if let Ok(n) = number.parse::<f64>() {
                    return Some(n);
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn angle_degrees(frame: &Value) -> Option<f64> {
    if let Some(camera) = mapping(frame, "camera") {
        for key in ["angle", "angle_degrees", "degrees", "angle_delta"] {
            if let Some(parsed) = as_degrees(camera.get(key)) {
                return Some(parsed);
            }
        }
    }
    degrees_in(&blob(frame))
}

fn resolved_index(frame: &Value, frames: &[Value], index: Option<usize>) -> usize {
    if let Some(index) = index {
        return index;
    }
    frames.iter().position(|item| item == frame).unwrap_or(0)
}

fn join_is_cut(frame: &Value) -> bool {
    match frame_field(frame, "join") {
        None => true,
        Some(Value::Str(raw)) => raw.trim().eq_ignore_ascii_case("cut"),
        _ => false,
    }
}

fn after_cut(frame: &Value, frames: &[Value], index: Option<usize>) -> bool {
    if resolved_index(frame, frames, index) == 0 {
        return false;
    }
    if chain_source(frame).is_some() {
        return false;
    }
    join_is_cut(frame)
}

fn offscreen_bits(frame: &Value) -> Vec<String> {
    let mut bits: Vec<String> = blob(frame).split(';').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
    for key in ["node_states", "object_states"] {
        if let Some(raw) = frame_field(frame, key).filter(|v| v.as_map().is_some()) {
            bits.extend(flatten(Some(raw)).into_iter().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()));
        }
    }
    bits
}

fn heard_not_shown(text: &str) -> bool {
    let folded = text.to_lowercase();
    for head in ["heard, not ", "heard not "] {
        if let Some(at) = folded.find(head) {
            let rest = &folded[at + head.len()..];
            if rest.starts_with("seen") || rest.starts_with("shown") {
                return true;
            }
        }
    }
    false
}

fn offscreen_event(frame: &Value) -> bool {
    for text in offscreen_bits(frame) {
        if heard_not_shown(&text) {
            return true;
        }
        let folded = text.to_lowercase();
        let off = folded.contains("offscreen") || folded.contains("off-screen") || folded.contains("off screen");
        if off && (has_word(&text, "heard") || has_word(&text, "sounding")) {
            return true;
        }
    }
    false
}

fn flag_ok(triggers: &Value, key: &str, actual: bool) -> bool {
    if triggers.get(key).is_none() {
        return true;
    }
    triggers.get(key).map(|v| v.truthy()).unwrap_or(false) == actual
}

fn angle_ok(triggers: &Value, frame: &Value, frames: &[Value], index: Option<usize>) -> bool {
    let Some(minimum) = triggers.get("min_angle_degrees") else { return true };
    let min = match minimum {
        Value::Int(n) => *n as f64,
        Value::Float(n) => *n,
        _ => return false,
    };
    let Some(angle) = angle_degrees(frame) else { return false };
    if angle < min {
        return false;
    }
    after_cut(frame, frames, index)
}

fn technique_matches(technique: &Value, frame: &Value, frames: &[Value], provider: &str, document: Option<&Value>, index: Option<usize>) -> bool {
    if let Some(Value::List(providers)) = technique.get("providers") {
        if !providers.iter().any(|item| py_str(item) == provider) {
            return false;
        }
    }
    let Some(triggers) = technique.get("triggers").filter(|v| v.as_map().is_some()) else { return false };
    let chained = chain_source(frame).is_some();
    if triggers.get("chained").is_some() && triggers.get("chained").map(|v| v.truthy()).unwrap_or(false) != chained {
        return false;
    }
    if triggers.get("fewer_characters_than_start").map(|v| v.truthy()).unwrap_or(false) && !removes(frame, frames) {
        return false;
    }
    if let Some(Value::List(verbs)) = triggers.get("motion_verbs") {
        if !verbs.is_empty() && !verb(&blob(frame), verbs) {
            return false;
        }
    }
    let flicker = explicit_flicker(frame);
    flag_ok(triggers, "flicker_clear", flicker)
        && flag_ok(triggers, "keep_list", !keep_names(frame, document).is_empty())
        && flag_ok(triggers, "sound_peak", sound_peak(frame))
        && flag_ok(triggers, "offscreen_event", offscreen_event(frame))
        && angle_ok(triggers, frame, frames, index)
}

fn keep_clear_warnings(document: &Value, frames: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, index + 1);
        for name in cleared_keep_names(frame, frames, Some(document)) {
            found.push(Value::Map(vec![
                ("code".into(), Value::Str("FLICKER_CLEARS_KEEP".into())),
                ("shot".into(), Value::Str(shot.clone())),
                ("message".into(), Value::Str(format!("{name} on {shot} is on the keep list and a flicker would clear that figure"))),
                ("recommendation".into(), Value::Str(format!("leave {name} in the frame or remove {name} from the keep list"))),
                ("character".into(), Value::Str(name)),
            ]));
        }
    }
    found
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let empty = Value::Map(vec![]);
    let document = payload.get("document").cloned().unwrap_or(empty.clone());
    let frames = match payload.get("frames") {
        Some(Value::List(items)) => items.clone(),
        _ => match document.get("frames") {
            Some(Value::List(items)) => items.clone(),
            _ => vec![],
        },
    };
    let frame = payload.get("frame").cloned().unwrap_or(empty);
    let index = payload.get("index").and_then(|v| match v { Value::Int(n) => Some(*n as usize), _ => None });
    let result = match call.as_str() {
        "extended_drift_hits" => extended_hits(&payload.get_str("kind"), &document, &frames).unwrap_or(Value::Null),
        "cleared_keep_names" => Value::List(cleared_keep_names(&frame, &frames, payload.get("document")).into_iter().map(Value::Str).collect()),
        "technique_matches" => Value::Bool(technique_matches(payload.get("technique").unwrap_or(&Value::Map(vec![])), &frame, &frames, &payload.get_str("provider"), payload.get("document"), index)),
        "keep_clear_warnings" => Value::List(keep_clear_warnings(&document, &frames)),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
