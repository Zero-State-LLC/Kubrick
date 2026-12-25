include!("../common.rs");

use std::sync::Mutex;

static CURRENT_CALL: Mutex<String> = Mutex::new(String::new());

fn as_float(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Bool(_)) | None | Some(Value::Null) => None,
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        Some(Value::Str(s)) => s.parse().ok(),
        _ => None,
    }
}

fn as_number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    }
}

fn shown(seconds: f64) -> String {
    if seconds.fract() == 0.0 { format!("{}", seconds as i64) } else { format!("{}", seconds) }
}

fn json_escape_ascii(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 || (c as u32) > 126 => {
                let code = c as u32;
                if code > 0xFFFF {
                    let n = code - 0x10000;
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", 0xD800 + (n >> 10), 0xDC00 + (n & 0x3FF)));
                } else {
                    out.push_str(&format!("\\u{:04x}", code));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn dumps_ascii(v: &Value, indent: usize, level: usize) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => {
            if n.fract() == 0.0 && n.is_finite() { format!("{:.1}", n) } else { format!("{}", n) }
        }
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => {
            if items.is_empty() { return "[]".into(); }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(indent * (level + 1)));
                out.push_str(&dumps_ascii(item, indent, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(indent * level));
            out.push(']');
            out
        }
        Value::Map(items) => {
            if items.is_empty() { return "{}".into(); }
            let mut out = String::from("{\n");
            for (i, (k, val)) in items.iter().enumerate() {
                out.push_str(&" ".repeat(indent * (level + 1)));
                out.push_str(&json_escape_ascii(k));
                out.push_str(": ");
                out.push_str(&dumps_ascii(val, indent, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(indent * level));
            out.push('}');
            out
        }
    }
}

fn jsonschema_present() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "import jsonschema"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn probe_trace() -> String {
    let path = format!("/tmp/kubrick-jsonschema-{}.py", std::process::id());
    let body = "import traceback\ndef load_model_capabilities():\n    import jsonschema\n    return jsonschema\ndef model_limits(*a, **k):\n    loaded = load_model_capabilities()\n    return loaded\ndef _bounds():\n    limits = model_limits(\"keyframe\")\n    return limits\ndef duration_refusal():\n    minimum, maximum, integer = _bounds()\n    return minimum\ndef ref_aspect_limits():\n    limits = model_limits(\"keyframe\")\n    return limits\ndef reference_aspect_refusal():\n    low, high = ref_aspect_limits()\n    return low\ndef billed_credits():\n    limits = model_limits(\"keyframe\")\n    return limits\nfor fn in (model_limits, duration_refusal, reference_aspect_refusal, billed_credits):\n    try:\n        fn()\n    except Exception:\n        print(traceback.format_exc(), end='')\n";
    let _ = fs::write(&path, body);
    let output = std::process::Command::new("python3").arg(&path).output();
    let _ = fs::remove_file(&path);
    output.ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

fn underline_after(trace: &str, stmt: &str) -> String {
    let mut lines = trace.lines();
    while let Some(cur) = lines.next() {
        if cur.trim() == stmt {
            let next = lines.next().unwrap_or("");
            if !next.trim().is_empty() && next.trim().chars().all(|c| c == '^' || c == '~') {
                return next.to_string();
            }
            return String::new();
        }
    }
    String::new()
}

fn marked(stmt: &str, trace: &str) -> String {
    let mark = underline_after(trace, stmt);
    if mark.is_empty() { String::new() } else { format!("{mark}\n") }
}

fn src_line(path: &Path, number: usize) -> String {
    fs::read_to_string(path).ok().and_then(|t| t.lines().nth(number - 1).map(|s| s.trim_start().to_string())).unwrap_or_default()
}

fn abort_missing_jsonschema(caller: &str) -> ! {
    let root = skill_root();
    let limits = root.join("src/kubrick/providers/provider_limits.py");
    let caps = root.join("src/kubrick/providers/provider_capabilities.py");
    let trace = probe_trace();
    let mut frames = String::new();
    match caller {
        "duration_refusal" => {
            let stmt = src_line(&limits, 75);
            frames.push_str(&format!("  File \"{}\", line 75, in duration_refusal\n    {}\n{}", limits.display(), stmt, marked(&stmt, &trace)));
            let stmt = src_line(&limits, 53);
            frames.push_str(&format!("  File \"{}\", line 53, in _bounds\n    {}\n{}", limits.display(), stmt, marked(&stmt, &trace)));
        }
        "reference_aspect_refusal" | "packet_reference_refusals" => {
            let stmt = src_line(&limits, 126);
            frames.push_str(&format!("  File \"{}\", line 126, in reference_aspect_refusal\n    {}\n{}", limits.display(), stmt, marked(&stmt, &trace)));
            let stmt = src_line(&limits, 99);
            frames.push_str(&format!("  File \"{}\", line 99, in ref_aspect_limits\n    {}\n{}", limits.display(), stmt, marked(&stmt, &trace)));
        }
        "billed_credits" => {
            let stmt = src_line(&limits, 232);
            frames.push_str(&format!("  File \"{}\", line 232, in billed_credits\n    {}\n{}", limits.display(), stmt, marked(&stmt, &trace)));
        }
        _ => {}
    }
    let load_stmt = src_line(&limits, 22);
    let import_stmt = src_line(&caps, 222);
    eprint!(
        "Traceback (most recent call last):\n{}  File \"{}\", line 22, in model_limits\n    {}\n{}  File \"{}\", line 222, in load_model_capabilities\n    {}\n{}ModuleNotFoundError: No module named 'jsonschema'\n",
        frames,
        limits.display(),
        load_stmt,
        marked(&load_stmt, &trace),
        caps.display(),
        import_stmt,
        marked(&import_stmt, &trace),
    );
    std::process::exit(1);
}

fn model_limits() -> Value {
    if !jsonschema_present() {
        let call = CURRENT_CALL.lock().map(|c| c.clone()).unwrap_or_default();
        abort_missing_jsonschema(&call);
    }
    let path = skill_root().join("assets/models/capabilities.yaml");
    let loaded = load_mapping_file(&path.display().to_string()).unwrap_or(Value::Map(vec![]));
    let provider = loaded.get("providers").and_then(|p| p.get("keyframe")).cloned().unwrap_or(Value::Map(vec![]));
    let model = provider.get_str("default_model");
    provider.get("models").and_then(|m| m.get(&model)).and_then(|m| m.get("limits")).cloned().unwrap_or(Value::Map(vec![]))
}

fn bounds() -> (f64, f64, bool) {
    let mut minimum = 4.0;
    let mut maximum = 30.0;
    let mut integer = true;
    let limits = model_limits();
    if let Some(durations) = limits.get("durations") {
        if let Some(v) = as_float(durations.get("min")) { minimum = v; }
        if let Some(v) = as_float(durations.get("max")) { maximum = v; }
        if durations.get("integer").is_some() {
            integer = matches!(durations.get("integer"), Some(Value::Bool(true)));
        }
    }
    (minimum, maximum, integer)
}

fn duration_refusal(seconds: f64, frame_id: &str) -> Value {
    let (minimum, maximum, integer) = bounds();
    if seconds > maximum {
        return Value::List(vec![
            Value::Str("DURATION_OUT_OF_RANGE".into()),
            Value::Str(format!(
                "DURATION_OUT_OF_RANGE: keyframe shot {frame_id} duration {}s is outside the allowed integer {}–{} seconds; refusing to clamp or drop the shot",
                shown(seconds), shown(minimum), shown(maximum)
            )),
        ]);
    }
    if integer && minimum <= seconds && seconds <= maximum && seconds.fract() != 0.0 {
        return Value::List(vec![
            Value::Str("DURATION_NONINTEGER".into()),
            Value::Str(format!(
                "DURATION_NONINTEGER: keyframe shot {frame_id} duration {}s is not a whole second; Seedance accepts integer durations from {} to {}; refusing to clamp or drop the shot",
                shown(seconds), shown(minimum), shown(maximum)
            )),
        ]);
    }
    Value::Null
}

fn ref_aspect_limits() -> (f64, f64) {
    let limits = model_limits();
    if let Some(Value::List(items)) = limits.get("ref_aspect") {
        if items.len() == 2 {
            if let (Some(low), Some(high)) = (as_float(items.first()), as_float(items.get(1))) {
                if high >= low {
                    return (low, high);
                }
            }
        }
    }
    (0.40, 2.50)
}

fn py_float(value: f64) -> String {
    if value.fract() == 0.0 { format!("{:.1}", value) } else { format!("{}", value) }
}

fn shown_dim(value: f64) -> String {
    if value.fract() == 0.0 { format!("{}", value as i64) } else { format!("{}", value) }
}

fn reference_aspect_refusal(width: Option<&Value>, height: Option<&Value>) -> Value {
    let wide = as_number(width);
    let tall = as_number(height);
    if wide.is_none() || tall.is_none() || tall.unwrap() <= 0.0 || wide.unwrap() <= 0.0 {
        return Value::Map(vec![
            ("code".into(), Value::Str("REF_ASPECT_OUT_OF_RANGE".into())),
            ("message".into(), Value::Str("REF_ASPECT_OUT_OF_RANGE: reference width and height must be positive numbers".into())),
            ("suggestion".into(), Value::Str("split the wide sheet into two tiles each with aspect at or below 2.50".into())),
        ]);
    }
    let wide = wide.unwrap();
    let tall = tall.unwrap();
    let aspect = wide / tall;
    let (low, high) = ref_aspect_limits();
    if low <= aspect && aspect <= high {
        return Value::Null;
    }
    let shown_aspect = (aspect * 10000.0).round() / 10000.0;
    Value::Map(vec![
        ("code".into(), Value::Str("REF_ASPECT_OUT_OF_RANGE".into())),
        ("aspect".into(), Value::Float(shown_aspect)),
        ("limit".into(), Value::List(vec![Value::Float(low), Value::Float(high)])),
        ("width".into(), Value::Float(wide)),
        ("height".into(), Value::Float(tall)),
        ("message".into(), Value::Str(format!(
            "REF_ASPECT_OUT_OF_RANGE: reference {}x{} has aspect {}, outside {}–{}",
            shown_dim(wide), shown_dim(tall), py_float(shown_aspect), py_float(low), py_float(high)
        ))),
        ("suggestion".into(), Value::Str("split the wide sheet into two tiles each with aspect at or below 2.50".into())),
    ])
}

fn dimensioned(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(v) if v.as_map().is_some() && (v.get("width").is_some() || v.get("height").is_some()) => vec![v.clone()],
        Some(Value::List(items)) => items.iter().filter(|item| item.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn packet_reference_refusals(packet: &Value) -> Value {
    let mut found = Vec::new();
    let mut pools = Vec::new();
    for key in ["referenceImages", "reference_images", "reference_assets"] {
        if packet.get(key).is_some() {
            pools.push(packet.get(key).cloned().unwrap());
        }
    }
    if let Some(Value::List(frames)) = packet.get("frames") {
        for frame in frames {
            if frame.as_map().is_none() { continue; }
            for key in ["referenceImages", "reference_images", "reference_assets"] {
                if frame.get(key).is_some() {
                    pools.push(frame.get(key).cloned().unwrap());
                }
            }
        }
    }
    for pool in pools {
        for item in dimensioned(Some(&pool)) {
            let refusal = reference_aspect_refusal(item.get("width"), item.get("height"));
            if refusal != Value::Null {
                found.push(refusal);
            }
        }
    }
    Value::List(found)
}

fn ratio_token(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            let mut digits = 0;
            while i < b.len() && b[i].is_ascii_digit() && digits < 2 { i += 1; digits += 1; }
            if i < b.len() && b[i] == b':' {
                i += 1;
                let mut d2 = 0;
                let mid = i;
                while i < b.len() && b[i].is_ascii_digit() && d2 < 2 { i += 1; d2 += 1; }
                if d2 > 0 {
                    let before_ok = start == 0 || !b[start - 1].is_ascii_digit();
                    let after_ok = i == b.len() || !b[i].is_ascii_digit();
                    if before_ok && after_ok {
                        return Some(text[start..i].to_string());
                    }
                }
                i = mid;
            }
        } else {
            i += 1;
        }
    }
    None
}

fn aspect_ratio_from(source: &Value) -> Option<String> {
    for key in ["aspectRatio", "aspect_ratio"] {
        if let Some(Value::Str(s)) = source.get(key) {
            if let Some(tok) = ratio_token(s) {
                return Some(tok);
            }
        }
    }
    None
}

fn explicit_aspect(packet: &Value) -> String {
    let mut sources = vec![packet.clone()];
    if let Some(shared) = packet.get("shared_constraints") {
        if shared.as_map().is_some() { sources.push(shared.clone()); }
    }
    if let Some(params) = packet.get("provider_parameters") {
        if params.as_map().is_some() { sources.push(params.clone()); }
    }
    if let Some(Value::List(frames)) = packet.get("frames") {
        if let Some(first) = frames.first() {
            if first.as_map().is_some() {
                sources.push(first.clone());
                if let Some(params) = first.get("provider_parameters") {
                    if params.as_map().is_some() { sources.push(params.clone()); }
                }
            }
        }
    }
    for source in sources {
        if let Some(found) = aspect_ratio_from(&source) {
            return found;
        }
    }
    String::new()
}

fn image_packet(packet: &Value, kind: &str) -> Value {
    let aspect = explicit_aspect(packet);
    if aspect.is_empty() {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("code".into(), Value::Str("BOARD_ASPECT_MISSING".into())),
            ("kind".into(), Value::Str(kind.into())),
            ("message".into(), Value::Str("BOARD_ASPECT_MISSING: board and still packets require aspectRatio; nano-banana-2 otherwise defaults to 16:9".into())),
            ("errors".into(), Value::List(vec![Value::Str("BOARD_ASPECT_MISSING".into())])),
        ]);
    }
    let mut prompt = String::new();
    if let Some(Value::List(frames)) = packet.get("frames") {
        if let Some(first) = frames.first() {
            if let Some(Value::Str(text)) = first.get("prompt") {
                prompt = text.trim().to_string();
            }
        }
    }
    Value::Map(vec![
        ("status".into(), Value::Str("PROPOSED".into())),
        ("kind".into(), Value::Str(kind.into())),
        ("model".into(), Value::Str("nano-banana-2".into())),
        ("aspectRatio".into(), Value::Str(aspect)),
        ("prompt".into(), Value::Str(prompt)),
    ])
}

fn billed_credits(seconds: f64, rate: f64) -> f64 {
    let limits = model_limits();
    if seconds.fract() == 0.0 {
        if let Some(billing) = limits.get("billing") {
            let key = format!("{}", seconds as i64);
            if let Some(price) = billing.get(&key).and_then(|v| as_float(Some(v))) {
                return price;
            }
        }
    }
    seconds * rate
}

fn short_beat_threshold(caps: &Value, document: Option<&Value>) -> f64 {
    if let Some(document) = document {
        if let Some(v) = as_float(document.get("short_beat_threshold_seconds")) {
            return v;
        }
    }
    as_float(caps.get("short_beat_threshold_seconds")).unwrap_or(2.0)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    if let Ok(mut slot) = CURRENT_CALL.lock() {
        *slot = call.clone();
    }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let result = match call.as_str() {
        "model_limits" => model_limits(),
        "duration_refusal" => duration_refusal(as_float(payload.get("seconds")).unwrap_or(0.0), &payload.get_str("frame_id")),
        "reference_aspect_refusal" => reference_aspect_refusal(payload.get("width"), payload.get("height")),
        "packet_reference_refusals" => packet_reference_refusals(payload.get("packet").unwrap_or(&Value::Map(vec![]))),
        "image_packet" => image_packet(payload.get("packet").unwrap_or(&Value::Map(vec![])), &{
            let kind = payload.get_str("kind");
            if kind.is_empty() { "board".into() } else { kind }
        }),
        "billed_credits" => Value::Float(billed_credits(as_float(payload.get("seconds")).unwrap_or(0.0), as_float(payload.get("rate")).unwrap_or(0.0))),
        "short_beat_threshold" => Value::Float(short_beat_threshold(payload.get("caps").unwrap_or(&Value::Map(vec![])), payload.get("document"))),
        _ => Value::Null,
    };
    println!("{}", dumps_ascii(&result, 2, 0));
}
