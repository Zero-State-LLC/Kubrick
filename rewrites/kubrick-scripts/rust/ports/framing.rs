include!("../common.rs");

fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for ch in s.chars() {
        if ch == quote || ch == '\\' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push(quote);
    out
}

fn as_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn as_mapping(value: Option<&Value>) -> Option<&Value> {
    match value {
        Some(v @ Value::Map(_)) => Some(v),
        _ => None,
    }
}

fn norm(value: Option<&Value>) -> String {
    as_text(value).to_lowercase().replace('-', "_").replace(' ', "_")
}

fn view(frame: &Value) -> Value {
    let mut merged = Vec::new();
    if let Some(Value::Map(params)) = frame.get("provider_parameters") {
        merged.extend(params.clone());
    }
    if let Some(items) = frame.as_map() {
        for (k, v) in items {
            map_set(&mut merged, k, v.clone());
        }
    }
    Value::Map(merged)
}

fn band(value: Option<&Value>) -> Option<(f64, f64)> {
    let Value::List(items) = value? else { return None };
    if items.len() != 2 {
        return None;
    }
    let num = |v: &Value| match v {
        Value::Bool(_) => None,
        Value::Int(n) => Some(*n as f64),
        Value::Float(n) => Some(*n),
        _ => None,
    };
    Some((num(&items[0])?, num(&items[1])?))
}

fn start_used(frame: &Value) -> bool {
    if let Some(start) = as_mapping(frame.get("start_frame")) {
        for key in ["asset", "sourceFrame", "source_shot"] {
            if !as_text(start.get(key)).is_empty() {
                return true;
            }
        }
    }
    if let Some(join) = as_mapping(frame.get("join")) {
        return !as_text(join.get("chain_from")).is_empty();
    }
    false
}

fn move_parts(frame: &Value) -> (Vec<String>, bool) {
    let Some(camera) = as_mapping(frame.get("camera")) else { return (vec![], false) };
    match camera.get("move") {
        Some(Value::Str(raw)) => (
            raw.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect(),
            false,
        ),
        Some(Value::List(items)) => (
            items.iter().filter_map(|item| item.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect(),
            true,
        ),
        _ => (vec![], false),
    }
}

fn motion_line(frame: &Value) -> Value {
    let view = view(frame);
    if !start_used(&view) {
        return Value::Null;
    }
    let action = as_text(view.get("action"));
    let (moves, _) = move_parts(&view);
    if action.is_empty() || moves.len() != 1 {
        return Value::Null;
    }
    Value::Str(format!("{action} as {}", moves[0]))
}

fn slot(parts: &[&str]) -> String {
    parts.iter().copied().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

fn lens(framing: &Value) -> String {
    match framing.get("lens_mm") {
        Some(Value::Bool(_)) | None => as_text(framing.get("lens")),
        Some(Value::Int(n)) => format!("{n}mm"),
        Some(Value::Float(n)) if n.fract() == 0.0 => format!("{}mm", *n as i64),
        Some(Value::Float(n)) => format!("{n}mm"),
        _ => as_text(framing.get("lens")),
    }
}

fn ratio_sentence(band: (f64, f64)) -> String {
    format!("head ratio {:.2} to {:.2}", band.0, band.1)
}

fn emitters(framing: &Value) -> Vec<String> {
    match framing.get("emitters") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => vec![format!("the {} stays dark", raw.trim())],
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| format!("the {} stays dark", s.trim()))
            .collect(),
        _ => vec![],
    }
}

fn board_prompt(framing: &Value, end_framing: Option<&Value>) -> String {
    let mut parts = Vec::new();
    let lead = slot(&[&as_text(framing.get("size")), &lens(framing)]);
    if !lead.is_empty() {
        parts.push(lead);
    }
    let angle = slot(&[&as_text(framing.get("angle")), &as_text(framing.get("height"))]);
    if !angle.is_empty() {
        parts.push(angle);
    }
    for key in ["placement", "crop"] {
        let text = as_text(framing.get(key));
        if !text.is_empty() {
            parts.push(text);
        }
    }
    if let Some(start) = band(framing.get("head_ratio")) {
        parts.push(ratio_sentence(start));
    }
    if let Some(end) = end_framing {
        if let Some(end_band) = band(end.get("head_ratio")) {
            parts.push(ratio_sentence(end_band));
        }
    }
    let facing = as_text(framing.get("facing"));
    if !facing.is_empty() {
        parts.push(facing);
    }
    parts.extend(emitters(framing));
    let key_side = as_text(framing.get("key_side"));
    if !key_side.is_empty() {
        parts.push(key_side);
    }
    parts.join("; ")
}

fn changed(start: &Value, end: &Value, key: &str) -> bool {
    let left = norm(start.get(key));
    let right = norm(end.get(key));
    !left.is_empty() && !right.is_empty() && left != right
}

fn needs_end_anchor(start: &Value, end: Option<&Value>) -> bool {
    let Some(end) = end else { return false };
    if changed(start, end, "size") || changed(start, end, "crop") {
        return true;
    }
    let (Some(left), Some(right)) = (band(start.get("head_ratio")), band(end.get("head_ratio"))) else {
        return false;
    };
    (((right.0 + right.1) / 2.0) - ((left.0 + left.1) / 2.0)).abs() > 0.05
}

fn end_anchor(frame: &Value) -> Value {
    let view = view(frame);
    let framing = as_mapping(view.get("framing")).cloned().unwrap_or(Value::Map(vec![]));
    let end = as_mapping(view.get("end_framing")).cloned();
    let mut limit = vec![
        ("field".into(), Value::Str("last_frame".into())),
        ("supported".into(), Value::Bool(false)),
        ("reason".into(), Value::Str("Keyframe create_movie schema has startImage and no end-image field".into())),
    ];
    if let Some(end) = &end {
        limit.push(("end_framing".into(), end.clone()));
    }
    let mut found = vec![
        ("needed".into(), Value::Bool(end.as_ref().map(|e| needs_end_anchor(&framing, Some(e))).unwrap_or(false))),
        ("last_frame".into(), Value::Map(limit)),
    ];
    if let Some(end) = &end {
        if let Some(b) = band(end.get("head_ratio")) {
            found.push(("head_ratio".into(), Value::List(vec![Value::Float(b.0), Value::Float(b.1)])));
        }
    }
    Value::Map(found)
}

fn py_round(n: f64) -> i64 {
    let floor = n.floor();
    let diff = n - floor;
    if (diff - 0.5).abs() < 1e-9 {
        let f = floor as i64;
        if f % 2 == 0 { f } else { f + 1 }
    } else {
        n.round() as i64
    }
}

fn safe_box(width: i64, height: i64) -> Value {
    Value::Map(vec![
        ("x0".into(), Value::Int(py_round(140.0 / 1080.0 * width as f64))),
        ("x1".into(), Value::Int(py_round(940.0 / 1080.0 * width as f64))),
        ("y0".into(), Value::Int(py_round(220.0 / 1920.0 * height as f64))),
        ("y1".into(), Value::Int(py_round(1436.0 / 1920.0 * height as f64))),
    ])
}

fn frame_id(frame: &Value, index: usize) -> String {
    let raw = as_text(frame.get("frame_id"));
    if raw.is_empty() { format!("frame-{index:03}") } else { raw }
}

fn crop_of(frame: &Value) -> String {
    for key in ["framing", "ask"] {
        if let Some(source) = as_mapping(frame.get(key)) {
            let crop = as_text(source.get("crop"));
            if !crop.is_empty() {
                return crop;
            }
        }
    }
    String::new()
}

fn wide_plate(frame: &Value) -> bool {
    let Some(location) = as_mapping(frame.get("location_ref")) else { return false };
    let plate = {
        let raw = location.get("plate").or_else(|| location.get("size"));
        norm(raw)
    };
    matches!(plate.as_str(), "wide" | "ws" | "full" | "establishing" | "wide_plate") || plate.starts_with("wide")
}

fn scoped(frame: &Value) -> bool {
    ["framing", "end_framing", "continuity", "location_ref", "video_prompt", "videoPrompt"]
        .iter()
        .any(|key| frame.get(key).is_some())
}

fn row(code: &str, shot: &str, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), Value::Str(shot.into())),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn explicit_video(frame: &Value) -> String {
    let a = as_text(frame.get("video_prompt"));
    if a.is_empty() { as_text(frame.get("videoPrompt")) } else { a }
}

fn reframe(text: &str) -> bool {
    let lower = text.to_lowercase();
    let tokens = ["wide", "medium", "close-up", "closeup", "ecu", "mcu", "cu", "full", "full shot", "knees-up", "kneesup", "head ratio", "head-ratio", "headratio"];
    for token in tokens {
        let mut start = 0;
        while let Some(pos) = lower[start..].find(token) {
            let at = start + pos;
            let before = at == 0 || !lower.as_bytes()[at - 1].is_ascii_alphanumeric();
            let end = at + token.len();
            let after = end == lower.len() || !lower.as_bytes()[end].is_ascii_alphanumeric();
            if before && after {
                return true;
            }
            start = at + 1;
        }
    }
    false
}

fn framing_rows(frame: &Value, shot: &str) -> Vec<Value> {
    let mut found = Vec::new();
    if start_used(frame) && reframe(&explicit_video(frame)) {
        found.push(row(
            "VIDEO_REFRAME_IGNORED",
            shot,
            "video prompt restates shot size or head ratio after a start frame",
            "keep the video line to one action and one camera move",
        ));
    }
    let crop = crop_of(frame);
    let location = as_mapping(frame.get("location_ref")).cloned().unwrap_or(Value::Map(vec![]));
    let precrop = as_text(location.get("precrop_to"));
    let tight = matches!(norm(Some(&Value::Str(crop.clone()))).as_str(), "knees_up" | "ecu" | "cu" | "close_up" | "extreme_close_up");
    if !crop.is_empty() && tight && wide_plate(frame) && norm(Some(&Value::Str(precrop))) != norm(Some(&Value::Str(crop.clone()))) {
        found.push(row(
            "WIDE_PLATE_OVERRIDES_CROP",
            shot,
            &format!("tight crop {crop} is asked over a wide location plate"),
            "set location_ref.precrop_to to the asked crop",
        ));
        found.push(row(
            "CROP_UNREACHABLE_FROM_PLATE",
            shot,
            &format!("crop {crop} is unreachable from the wide plate without precrop_to"),
            "pre-crop the plate, or ask for a crop the plate can reach",
        ));
    }
    let framing = as_mapping(frame.get("framing")).cloned().unwrap_or(Value::Map(vec![]));
    let proportion = as_text(framing.get("proportion"));
    if !proportion.is_empty() && band(framing.get("head_ratio")).is_none() {
        found.push(row(
            "ADJECTIVE_PROPORTION",
            shot,
            &format!("proportion {} has no numeric head_ratio", py_repr_str(&proportion)),
            "set framing.head_ratio to a low and high number",
        ));
    }
    let (moves, _) = move_parts(frame);
    let end = as_mapping(frame.get("end_framing"));
    let pushing = moves.iter().any(|m| matches!(norm(Some(&Value::Str(m.clone()))).as_str(), "push_in" | "pull_out"));
    if pushing && end.is_none() {
        found.push(row(
            "MOVE_WITHOUT_END_ANCHOR",
            shot,
            &format!("{} has no end_framing anchor", moves.join(", ")),
            "add end_framing with a head_ratio band or a crop",
        ));
    }
    if let Some(end) = end {
        if band(end.get("head_ratio")).is_none() && as_text(end.get("crop")).is_empty() {
            found.push(row(
                "MOVE_TARGET_MISSING",
                shot,
                "end_framing has no head_ratio or crop target",
                "set end_framing.head_ratio or end_framing.crop",
            ));
        }
        if needs_end_anchor(&framing, Some(end)) {
            let mut target = String::new();
            if let Some(b) = band(end.get("head_ratio")) {
                target = format!(" Target head ratio {:.2} to {:.2}.", b.0, b.1);
            }
            found.push(row(
                "END_IMAGE_UNSUPPORTED",
                shot,
                &format!("Keyframe create_movie schema has startImage and no end-image field.{target}"),
                "Record the end framing on prep. Do not add a last-frame shot field.",
            ));
        }
    }
    found
}

fn axis(frame: &Value) -> String {
    as_mapping(frame.get("continuity")).map(|c| as_text(c.get("axis_side"))).unwrap_or_default()
}

fn bridged(frame: &Value) -> bool {
    matches!(as_mapping(frame.get("continuity")).and_then(|c| c.get("axis_bridge")), Some(Value::Bool(true)))
}

fn framing_warnings(frames: &Value) -> Value {
    let mut found = Vec::new();
    let mut previous = String::new();
    let Some(Value::List(items)) = Some(frames) else { return Value::List(found) };
    for (idx, frame) in items.iter().enumerate() {
        if frame.as_map().is_none() {
            continue;
        }
        let view = view(frame);
        let shot = frame_id(frame, idx + 1);
        let (moves, listed) = move_parts(&view);
        if listed && moves.len() >= 2 {
            found.push(row(
                "MOVE_CHAIN_CONFLICT",
                &shot,
                &format!("{} are two primary moves", moves.join(", ")),
                "keep one primary move on the shot",
            ));
        }
        if scoped(&view) {
            found.extend(framing_rows(&view, &shot));
            let side = axis(&view);
            if !side.is_empty() && !previous.is_empty() && side.to_lowercase() != previous.to_lowercase() && !bridged(&view) {
                found.push(row(
                    "AXIS_CROSS_UNBRIDGED",
                    &shot,
                    &format!("axis side {previous} to {side} is not bridged"),
                    "set continuity.axis_bridge, or keep the axis side",
                ));
            }
            if !side.is_empty() {
                previous = side;
            }
        }
    }
    Value::List(found)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let result = match call.as_str() {
        "motion_line" => motion_line(payload.get("frame").unwrap_or(&Value::Map(vec![]))),
        "board_prompt" => Value::Str(board_prompt(
            payload.get("framing").unwrap_or(&Value::Map(vec![])),
            payload.get("end_framing"),
        )),
        "needs_end_anchor" => Value::Bool(needs_end_anchor(
            payload.get("start").unwrap_or(&Value::Map(vec![])),
            payload.get("end"),
        )),
        "end_anchor" => end_anchor(payload.get("frame").unwrap_or(&Value::Map(vec![]))),
        "safe_box" => safe_box(
            payload.get("width").and_then(|v| match v { Value::Int(n) => Some(*n), _ => None }).unwrap_or(0),
            payload.get("height").and_then(|v| match v { Value::Int(n) => Some(*n), _ => None }).unwrap_or(0),
        ),
        "framing_warnings" => framing_warnings(payload.get("frames").unwrap_or(&Value::List(vec![]))),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
