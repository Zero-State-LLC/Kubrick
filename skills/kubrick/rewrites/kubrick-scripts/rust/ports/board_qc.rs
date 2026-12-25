include!("../common.rs");
include!("../path_safety.rs");
include!("../vision_core.rs");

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
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn dumps_ascii(v: &Value, level: usize) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => {
            if items.is_empty() { return "[]".into(); }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&dumps_ascii(item, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push(']');
            out
        }
        Value::Map(items) => {
            if items.is_empty() { return "{}".into(); }
            let mut out = String::from("{\n");
            for (i, (k, val)) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&json_escape_ascii(k));
                out.push_str(": ");
                out.push_str(&dumps_ascii(val, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push('}');
            out
        }
    }
}

fn help_text() -> &'static str {
    "usage: board_qc.py [-h] --input INPUT [--case CASE] [--out OUT]\n\nScore a board fixture. No vision call and no spend.\n\noptions:\n  -h, --help     show this help message and exit\n  --input INPUT\n  --case CASE\n  --out OUT\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("usage: board_qc.py [-h] --input INPUT [--case CASE] [--out OUT]\n");
    eprintln!("board_qc.py: error: {message}");
    std::process::exit(2);
}

fn load_mapping(path: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|_| format!("[Errno 2] No such file or directory: '{path}'"))?;
    let data = if path.to_lowercase().ends_with(".json") { parse_json(&text)? } else { parse_yaml(&text)? };
    if matches!(data, Value::Null) || matches!(&data, Value::Map(m) if m.is_empty()) || matches!(&data, Value::List(l) if l.is_empty()) {
        return Ok(Value::Map(vec![]));
    }
    if data.as_map().is_none() {
        return Err(format!("{path} must contain a mapping"));
    }
    Ok(data)
}

fn rows(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.iter().filter(|i| i.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn one(value: Option<&Value>) -> Value {
    rows(value).into_iter().next().unwrap_or(Value::Map(vec![]))
}

fn measured(frame: &Value) -> Value {
    if let Some(Value::Map(items)) = frame.get("board_measurements") {
        return Value::Map(items.clone());
    }
    let mut out = Vec::new();
    if let Some(map) = frame.as_map() {
        for (k, v) in map {
            if k != "board_measurements" {
                out.push((k.clone(), v.clone()));
            }
        }
    }
    Value::Map(out)
}

fn defect_row(hold_id: &str, score: i64, code: Option<&str>, warning: Option<&str>) -> Value {
    let mut row = vec![
        ("hold_id".into(), Value::Str(hold_id.into())),
        ("score".into(), Value::Int(score)),
        ("t_start".into(), Value::Float(0.0)),
        ("t_end".into(), Value::Float(0.0)),
        ("status".into(), Value::Str(if score >= 2 { "FAIL".into() } else { "PASS".into() })),
    ];
    if score >= 2 {
        if let Some(code) = code {
            row.push(("defect_code".into(), Value::Str(code.into())));
            let warn = warning.map(|s| s.to_string()).unwrap_or_else(|| match code {
                "edge_cut" => "EDGE_CUT".into(),
                "safe_zone" => "SAFE_ZONE_VIOLATION".into(),
                "ref_copy" => "PREV_BOARD_REF_COPY".into(),
                "asymmetry_turn" => "ASYMMETRY_TURN_RISK".into(),
                other => other.into(),
            });
            row.push(("warning_code".into(), Value::Str(warn)));
            if code == "crop_line" || code == "safe_zone" {
                row.push(("blocks".into(), Value::Bool(true)));
            }
        }
    }
    Value::Map(row)
}

fn ask_band(ask: &Value, measured: &Value, key: &str, hold_id: &str) -> Vec<Value> {
    let Some(Value::List(raw)) = ask.get(key) else { return vec![] };
    if raw.len() != 2 { return vec![]; }
    let low = as_number_qc(raw.first());
    let high = as_number_qc(raw.get(1));
    let value = as_number_qc(measured.get(key));
    let (Some(low), Some(high), Some(value)) = (low, high, value) else {
        return vec![evidence_gap(hold_id, &format!("{key} is missing"))];
    };
    let score = if low <= value && value <= high { 0 } else { 2 };
    vec![defect_row(hold_id, score, if score == 2 { Some(key) } else { None }, None)]
}

fn safe_zone(measured: &Value) -> Vec<Value> {
    if measured.get("face_point").is_none() { return vec![]; }
    let Some(Value::List(raw)) = measured.get("face_point") else {
        return vec![evidence_gap("safe_zone", "face_point is missing")];
    };
    if raw.len() != 2 { return vec![evidence_gap("safe_zone", "face_point is missing")]; }
    let (Some(x), Some(y)) = (as_number_qc(raw.first()), as_number_qc(raw.get(1))) else {
        return vec![evidence_gap("safe_zone", "face_point is missing")];
    };
    let inside = 0.13 <= x && x <= 0.87 && 0.115 <= y && y <= 0.748;
    if inside {
        vec![defect_row("safe_zone", 0, None, None)]
    } else {
        vec![defect_row("safe_zone", 2, Some("safe_zone"), Some("SAFE_ZONE_VIOLATION"))]
    }
}

fn tilt(ask: &Value, measured: &Value) -> Vec<Value> {
    if measured.get("horizon_tilt").is_none() { return vec![]; }
    let limit = as_number_qc(ask.get("horizon_tilt_max")).unwrap_or(2.0);
    let Some(value) = as_number_qc(measured.get("horizon_tilt")) else {
        return vec![evidence_gap("horizon", "horizon_tilt is missing")];
    };
    let score = if value.abs() > limit { 2 } else { 0 };
    vec![defect_row("horizon", score, if score == 2 { Some("horizon_tilt") } else { None }, None)]
}

fn flag_off(measured: &Value, key: &str, hold_id: &str, code: &str) -> Vec<Value> {
    if measured.get(key).is_none() { return vec![]; }
    match measured.get(key) {
        Some(Value::Bool(true)) => vec![defect_row(hold_id, 0, None, None)],
        Some(Value::Bool(false)) => vec![defect_row(hold_id, 2, Some(code), None)],
        _ => vec![evidence_gap(hold_id, &format!("{key} is missing"))],
    }
}

fn axis(measured: &Value) -> Vec<Value> {
    if measured.get("axis_crossed").is_none() { return vec![]; }
    let Some(Value::Bool(crossed)) = measured.get("axis_crossed") else {
        return vec![evidence_gap("axis", "axis_crossed is missing")];
    };
    let bridged = matches!(measured.get("axis_bridge"), Some(Value::Bool(true)));
    let score = if *crossed && !bridged { 2 } else { 0 };
    vec![defect_row("axis", score, if score == 2 { Some("screen_dir_180") } else { None }, None)]
}

fn brightness(ask: &Value, measured: &Value) -> Vec<Value> {
    if measured.get("brightness").is_none() && ask.get("brightness_max").is_none() { return vec![]; }
    let (Some(limit), Some(value)) = (as_number_qc(ask.get("brightness_max")), as_number_qc(measured.get("brightness"))) else {
        return vec![evidence_gap("brightness", "brightness is missing")];
    };
    let score = if value > limit { 2 } else { 0 };
    vec![defect_row("brightness", score, if score == 2 { Some("brightness") } else { None }, None)]
}

fn text_check(ask: &Value, measured: &Value) -> Vec<Value> {
    if ask.get("text_render").is_none() && measured.get("text_present").is_none() { return vec![]; }
    let Some(Value::Bool(present)) = measured.get("text_present") else {
        return vec![evidence_gap("text", "text_present is missing")];
    };
    let allowed = matches!(ask.get("text_render"), Some(Value::Bool(true)));
    let score = if *present && !allowed { 2 } else { 0 };
    vec![defect_row("text", score, if score == 2 { Some("text_render") } else { None }, None)]
}

fn count_check(ask: &Value, measured: &Value) -> Vec<Value> {
    if ask.get("char_count").is_none() && measured.get("char_count").is_none() { return vec![]; }
    match (ask.get("char_count"), measured.get("char_count")) {
        (Some(Value::Int(want)), Some(Value::Int(got))) => {
            let score = if want == got { 0 } else { 2 };
            vec![defect_row("characters", score, if score == 2 { Some("char_count") } else { None }, None)]
        }
        _ => vec![evidence_gap("characters", "char_count is missing")],
    }
}

fn turn(measured: &Value) -> Vec<Value> {
    if !matches!(measured.get("asymmetry_locked"), Some(Value::Bool(true))) { return vec![]; }
    let Some(Value::Str(pose)) = measured.get("pose") else {
        return vec![evidence_gap("asymmetry", "pose is missing")];
    };
    let risk = matches!(pose.trim(), "three_quarter" | "three_quarter_l" | "three_quarter_r");
    if risk {
        vec![defect_row("asymmetry", 2, Some("asymmetry_turn"), Some("ASYMMETRY_TURN_RISK"))]
    } else {
        vec![defect_row("asymmetry", 0, None, None)]
    }
}

fn extra(ask: &Value, measured: &Value) -> Vec<Value> {
    let mut rows = Vec::new();
    rows.extend(ask_band(ask, measured, "headroom_frac", "headroom"));
    rows.extend(ask_band(ask, measured, "eyeline_y", "eyeline"));
    rows.extend(safe_zone(measured));
    rows.extend(tilt(ask, measured));
    rows.extend(flag_off(measured, "lead_room_ok", "lead_room", "lead_room"));
    rows.extend(axis(measured));
    rows.extend(brightness(ask, measured));
    rows.extend(text_check(ask, measured));
    rows.extend(count_check(ask, measured));
    rows.extend(turn(measured));
    rows
}

fn defects_of(value: Option<&Value>) -> Vec<Value> {
    let mut found = Vec::new();
    for row in rows(value) {
        let mut row = row;
        let code = row.get("defect_code").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if let Value::Map(map) = &mut row {
            if code == "edge_cut" {
                map_set(map, "warning_code", Value::Str("EDGE_CUT".into()));
                map_set(map, "blocks", Value::Bool(false));
            } else if code == "ref_copy" {
                map_set(map, "warning_code", Value::Str("PREV_BOARD_REF_COPY".into()));
            } else if code == "crop_line" {
                map_set(map, "blocks", Value::Bool(true));
            }
        }
        found.push(row);
    }
    found
}

fn score_board(document: &Value) -> Value {
    let frame = one(document.get("frames"));
    let measured = measured(&frame);
    let ask = document.get("ask").filter(|v| v.as_map().is_some()).cloned()
        .or_else(|| frame.get("ask").filter(|v| v.as_map().is_some()).cloned())
        .unwrap_or(Value::Map(vec![]));
    let id = document.get("id").cloned()
        .or_else(|| frame.get("frame_id").cloned())
        .unwrap_or(Value::Str("board".into()));
    let subject = document.get("subject").cloned().unwrap_or(Value::Str("non_human".into()));
    let take = score_take(&Value::Map(vec![
        ("id".into(), id),
        ("duration_seconds".into(), Value::Int(1)),
        ("subject".into(), subject),
        ("ask".into(), ask.clone()),
        ("frames".into(), Value::List(vec![measured.clone()])),
        ("ref_copy".into(), Value::Bool(matches!(measured.get("ref_copy"), Some(Value::Bool(true))))),
    ]));
    let extra_rows = extra(&ask, &measured);
    let mut defects = defects_of(take.get("defects"));
    defects.extend(extra_rows.iter().filter(|row| matches!(row.get("score"), Some(Value::Int(2)))).cloned());
    let mut checks = rows(take.get("checks"));
    checks.extend(extra_rows);
    let missing = checks.iter().any(|row| row.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE"));
    let status = if missing { "NOT_COMPUTABLE" } else { "PROPOSED" };
    Value::Map(vec![
        ("status".into(), Value::Str(status.into())),
        ("authority".into(), Value::Str(status.into())),
        ("shot_id".into(), take.get("shot_id").cloned().unwrap_or(Value::Null)),
        ("checks".into(), Value::List(checks)),
        ("defects".into(), Value::List(defects)),
    ])
}

fn sibling(name: &str) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(name);
            if candidate.is_file() { return candidate; }
        }
    }
    PathBuf::from("/tmp/kubrick-rewrite-bin").join(name)
}

fn call_lint(call: &str, payload: &Value) -> Value {
    let output = std::process::Command::new(sibling("reference_lint"))
        .args(["--call", call, "--json", &dumps_sorted_compact(payload)])
        .output()
        .expect("reference_lint");
    parse_json(String::from_utf8_lossy(&output.stdout).trim()).unwrap_or(Value::Null)
}

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(value) = frame.get(key) {
        if !matches!(value, Value::Null) { return Some(value); }
    }
    frame.get("provider_parameters").and_then(|p| p.get(key)).filter(|v| !matches!(v, Value::Null))
}

fn frame_id(frame: &Value, index: usize) -> String {
    match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => format!("frame-{index:03}"),
    }
}

fn start_carries(frame: &Value) -> bool {
    if let Some(join) = frame_field(frame, "join") {
        if let Some(Value::Str(source)) = join.get("chain_from") {
            if !source.trim().is_empty() { return true; }
        }
    }
    let join_cut = match frame_field(frame, "join") {
        Some(Value::Str(s)) if s == "cut" => true,
        Some(join) if join.as_map().is_some() => {
            let kind = join.get("type").filter(|v| !matches!(v, Value::Null)).or_else(|| join.get("join"));
            matches!(kind, Some(Value::Str(s)) if s == "cut")
        }
        _ => false,
    };
    let inherited = match frame_field(frame, "start_frame") {
        Some(start) if start.as_map().is_some() => {
            matches!(start.get("inherited"), Some(Value::Bool(true)))
                || matches!(start.get("source_shot"), Some(Value::Str(s)) if !s.trim().is_empty())
        }
        _ => false,
    };
    if join_cut && inherited { return false; }
    matches!(frame_field(frame, "start_frame"), Some(v) if v.as_map().is_some())
}

fn carrier_record(lock_id: &str, carrier: &str, evidence: Option<&str>, status: &str, code: Option<&str>, detail: Option<&str>) -> Value {
    let mut row = vec![
        ("lock_id".into(), Value::Str(lock_id.into())),
        ("carrier".into(), Value::Str(carrier.into())),
        ("evidence".into(), evidence.map(|s| Value::Str(s.into())).unwrap_or(Value::Null)),
        ("status".into(), Value::Str(status.into())),
    ];
    if let Some(code) = code { row.push(("code".into(), Value::Str(code.into()))); }
    if let Some(detail) = detail { row.push(("detail".into(), Value::Str(detail.into()))); }
    if status == "contradicted" && lock_id.to_lowercase().contains("hand") {
        row.push(("recommendation".into(), Value::Str("refs-only with a material insert plus an identity ref".into())));
    }
    Value::Map(row)
}

fn image_status(frame: &Value, lock_id: &str, text: &str, lock: Option<&Value>) -> (String, Option<String>, Option<String>, Option<String>) {
    if let Some(Value::List(items)) = frame_field(frame, "board_evidence") {
        for item in items {
            if item.get("lock_id").map(py_str).unwrap_or_default() != lock_id { continue; }
            match item.get("status").and_then(|v| v.as_str()) {
                Some("verified") => return ("verified".into(), Some("board_evidence".into()), None, None),
                Some("contradicted") => return ("contradicted".into(), Some("board_evidence".into()), Some("BOARD_LOCK_CONTRADICTED".into()), None),
                Some("unverified") => return ("unverified".into(), None, Some("BOARD_LOCK_UNVERIFIED".into()), None),
                _ => {}
            }
        }
    }
    let measured = frame_field(frame, "board_measurements").cloned().unwrap_or(Value::Map(vec![]));
    if let Some(Value::Str(hands)) = measured.get("hands") {
        let mut blob = text.to_lowercase();
        if let Some(lock) = lock {
            for key in ["id", "text", "positive", "negative"] {
                if let Some(Value::Str(v)) = lock.get(key) { blob.push(' '); blob.push_str(&v.to_lowercase()); }
            }
        }
        if blob.contains("hand") || blob.contains("silicon") {
            if hands.trim() == "human" {
                return ("contradicted".into(), Some("hands".into()), Some("BOARD_LOCK_CONTRADICTED".into()), Some("HUMAN_HAND_ON_SILICON_LOCK".into()));
            }
            if hands.trim() == "silicon" {
                return ("verified".into(), Some("hands".into()), None, None);
            }
        }
    }
    ("unverified".into(), None, Some("BOARD_LOCK_UNVERIFIED".into()), None)
}

fn as_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn resolve_path(path: &str, base: &Path) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() { candidate } else { base.join(candidate) }
}

fn file_sha256(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(sha256_hex(&bytes))
}

fn fingerprint(value: &Value) -> String {
    sha256_hex(dumps_sorted_compact(value).as_bytes())
}

fn board_source(frame: &Value, base: &Path) -> Option<PathBuf> {
    let start = frame.get("start_frame").cloned().unwrap_or(Value::Map(vec![]));
    let explicit = {
        let a = as_text(frame.get("board_image"));
        if a.is_empty() { as_text(start.get("board_image")) } else { a }
    };
    if !explicit.is_empty() {
        return Some(resolve_path(&explicit, base));
    }
    let asset = as_text(start.get("asset"));
    if asset.is_empty() { return None; }
    let resolved = resolve_path(&asset, base);
    let suffix = resolved.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    if matches!(suffix.as_str(), "png" | "jpg" | "jpeg" | "webp") && resolved.is_file() {
        Some(resolved)
    } else {
        None
    }
}

fn on_screen(frame: &Value, names: &[String]) -> Vec<String> {
    if let Some(Value::List(cast)) = frame.get("cast") {
        let present: Vec<String> = cast.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        return names.iter().filter(|n| present.iter().any(|p| p == *n)).cloned().collect();
    }
    if let Some(Value::List(chars)) = frame.get("characters") {
        let present: Vec<String> = chars.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if !present.is_empty() {
            return names.iter().filter(|n| present.iter().any(|p| p == *n)).cloned().collect();
        }
    }
    names.to_vec()
}

fn identity_views(spec: &Value, base: &Path) -> Vec<PathBuf> {
    let pack = spec.get("ref_pack").cloned().unwrap_or(Value::Map(vec![]));
    let mut found = Vec::new();
    for group in ["views", "head_lock"] {
        let raw = pack.get(group).cloned().unwrap_or(Value::Null);
        let rows = match raw {
            Value::Map(_) => vec![raw],
            Value::List(items) => items,
            _ => vec![],
        };
        for row in rows {
            let role = {
                let text = as_text(row.get("ref_role"));
                if text.is_empty() { "identity".into() } else { text }
            };
            let path = as_text(row.get("path"));
            if !path.is_empty() && role == "identity" {
                found.push(resolve_path(&path, base));
            }
        }
    }
    found
}

fn split_lock_clauses(text: &str) -> Vec<String> {
    let trimmed = text.trim().trim_end_matches('.').to_string();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i < chars.len() {
        let sep = chars[i] == ',' || chars[i] == ';';
        let and = i + 3 <= chars.len()
            && chars[i..].iter().take(3).map(|c| c.to_ascii_lowercase()).collect::<String>() == "and"
            && (i == 0 || chars[i - 1].is_whitespace())
            && chars.get(i + 3).map(|c| c.is_whitespace()).unwrap_or(false);
        if sep || and {
            let piece = current.trim().to_string();
            if !piece.is_empty() { parts.push(piece); }
            current.clear();
            i += if and { 3 } else { 1 };
            while i < chars.len() && chars[i].is_whitespace() { i += 1; }
            continue;
        }
        current.push(chars[i]);
        i += 1;
    }
    let piece = current.trim().to_string();
    if !piece.is_empty() { parts.push(piece); }
    let mut clauses: Vec<String> = Vec::new();
    for part in parts {
        let lower = part.to_lowercase();
        let starts = lower.starts_with("no ") || lower.starts_with("not ") || lower.starts_with("never ") || lower.contains(" never ");
        if !clauses.is_empty() && !starts {
            let last = clauses.len() - 1;
            clauses[last] = format!("{}, {}", clauses[last], part);
        } else {
            clauses.push(part);
        }
    }
    clauses
}

fn base_verb(verb: &str) -> String {
    let lowered = verb.to_lowercase();
    if lowered == "has" { return "have".into(); }
    if lowered == "does" { return "do".into(); }
    if lowered == "goes" { return "go".into(); }
    if lowered.ends_with("ies") && verb.len() > 4 { return format!("{}y", &verb[..verb.len()-3]); }
    if ["ches","shes","xes","sses","zes"].iter().any(|s| lowered.ends_with(s)) { return verb[..verb.len()-2].to_string(); }
    if lowered.ends_with('s') && !lowered.ends_with("ss") { return verb[..verb.len()-1].to_string(); }
    verb.to_string()
}

fn clause_question(clause: &str) -> (String, String) {
    let lowered = clause.to_lowercase();
    for neg in ["no ", "not "] {
        if lowered.starts_with(neg) {
            return (format!("Does the character show any {}?", clause[neg.len()..].trim()), "no".into());
        }
    }
    if let Some(idx) = lowered.find(" never ") {
        let subject = clause[..idx].trim();
        let rest = clause[idx + 7..].trim();
        let mut words = rest.split_whitespace();
        let verb = words.next().unwrap_or("");
        let tail = rest[verb.len()..].trim_end();
        let subj_words: Vec<&str> = subject.split_whitespace().collect();
        let question = if subj_words.len() > 1 && matches!(subj_words.last().map(|s| s.to_lowercase()).as_deref(), Some("is" | "are")) {
            let copula = subj_words.last().unwrap();
            let mut cap = copula.to_lowercase();
            if let Some(first) = cap.get_mut(0..1) { first.make_ascii_uppercase(); }
            format!("{cap} {} {verb}{tail}?", subj_words[..subj_words.len()-1].join(" "))
        } else {
            let head = subj_words.last().copied().unwrap_or("").to_lowercase();
            let plural = head.ends_with('s') && !head.ends_with("ss");
            format!("{} {subject} {}{tail}?", if plural { "Do" } else { "Does" }, base_verb(verb))
        };
        return (question, "no".into());
    }
    let finite = ["is","are","has","have","stays","stay"].iter().any(|w| lowered.split(|c: char| !c.is_alphanumeric()).any(|p| p == *w));
    if finite {
        (format!("Is it true in this image that {clause}?"), "yes".into())
    } else {
        (format!("Does the character show {clause}?"), "yes".into())
    }
}

fn severity_of(row: &Value, question: &str, inherited: Option<&Value>) -> Option<String> {
    let raw = row.get("severity").or(inherited);
    let Some(raw) = raw else {
        let lower = question.to_lowercase();
        return Some(if lower.split(|c: char| !c.is_alphanumeric()).any(|p| p == "left" || p == "right") { "warn".into() } else { "block".into() });
    };
    if matches!(raw, Value::Null) {
        let lower = question.to_lowercase();
        return Some(if lower.split(|c: char| !c.is_alphanumeric()).any(|p| p == "left" || p == "right") { "warn".into() } else { "block".into() });
    }
    let value = py_str(raw).trim().to_lowercase();
    if value == "block" || value == "warn" { Some(value) } else { None }
}

fn check_row(lock_id: &str, question: &str, expect: &str, severity: &str, part: &str, source: &str) -> Value {
    Value::Map(vec![
        ("lock_id".into(), Value::Str(lock_id.into())),
        ("question".into(), Value::Str(question.into())),
        ("expect".into(), Value::Str(expect.into())),
        ("severity".into(), Value::Str(severity.into())),
        ("part".into(), Value::Str(part.into())),
        ("lock_text".into(), Value::Str(source.into())),
    ])
}

fn invalid_check(lock_id: &str, question: &str, error: &str) -> Value {
    Value::Map(vec![
        ("lock_id".into(), Value::Str(lock_id.into())),
        ("question".into(), Value::Str(question.into())),
        ("expect".into(), Value::Str(String::new())),
        ("severity".into(), Value::Str("block".into())),
        ("part".into(), Value::Str(String::new())),
        ("lock_text".into(), Value::Str(question.into())),
        ("error".into(), Value::Str(error.into())),
    ])
}

fn expect_text(raw: Option<&Value>) -> String {
    match raw {
        Some(Value::Bool(true)) => "yes".into(),
        Some(Value::Bool(false)) => "no".into(),
        None | Some(Value::Null) => "yes".into(),
        Some(Value::Str(s)) if s.is_empty() => "yes".into(),
        Some(other) => py_str(other).trim().to_lowercase(),
    }
}

fn explicit_checks(lock_id: &str, rows: &[Value], inherited: Option<&Value>) -> Vec<Value> {
    let mut found = Vec::new();
    for (offset, row) in rows.iter().enumerate() {
        let index = offset + 1;
        if row.as_map().is_none() {
            found.push(invalid_check(lock_id, "", &format!("check {index} is not a mapping")));
            continue;
        }
        let question = row.get("question").map(py_str).unwrap_or_default().trim().to_string();
        let expect = expect_text(row.get("expect"));
        let severity = severity_of(row, &question, inherited);
        if question.is_empty() {
            found.push(invalid_check(lock_id, "", &format!("check {index} has no question")));
        } else if expect != "yes" && expect != "no" {
            found.push(invalid_check(lock_id, &question, &format!("expect must be yes or no, not {}", py_repr_board(row.get("expect")))));
        } else if severity.is_none() {
            let raw = row.get("severity").or(inherited);
            found.push(invalid_check(lock_id, &question, &format!("severity must be block or warn, not {}", py_repr_board(raw))));
        } else {
            found.push(check_row(lock_id, &question, &expect, &severity.unwrap(), &index.to_string(), &question));
        }
    }
    found
}

fn py_repr_board(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "None".into(),
        Some(Value::Bool(true)) => "True".into(),
        Some(Value::Bool(false)) => "False".into(),
        Some(Value::Str(s)) => format!("'{s}'"),
        Some(other) => py_str(other),
    }
}

fn atomic_checks(name: &str, lock_id: &str, text: &str, severity: Option<&Value>) -> Vec<Value> {
    let mut found = Vec::new();
    for (offset, clause) in split_lock_clauses(text).into_iter().enumerate() {
        let (body, expect) = clause_question(&clause);
        let question = format!("Answer only yes or no. Look at the character {name} in this image. {body}");
        let row = Value::Map(vec![("severity".into(), severity.cloned().unwrap_or(Value::Null))]);
        let level = severity_of(&row, &body, None);
        if level.is_none() {
            found.push(invalid_check(lock_id, &question, &format!("severity must be block or warn, not {}", py_repr_board(severity))));
            continue;
        }
        found.push(check_row(lock_id, &question, &expect, &level.unwrap(), &(offset + 1).to_string(), text));
    }
    found
}

fn lock_text(row: &Value) -> String {
    let negative = as_text(row.get("negative"));
    if !negative.is_empty() { return negative; }
    let positive = as_text(row.get("positive"));
    if !positive.is_empty() { return positive; }
    as_text(row.get("text"))
}

fn lock_questions(document: &Value, name: &str, spec: &Value) -> Vec<Value> {
    let mut rows = Vec::new();
    for key in ["character_locks", "locks"] {
        if let Some(Value::List(items)) = spec.get(key) {
            for item in items {
                if let Value::Str(text) = item {
                    if !text.trim().is_empty() { rows.push((text.trim().to_string(), text.trim().to_string(), Value::Map(vec![]))); }
                } else if item.as_map().is_some() {
                    let text = lock_text(item);
                    if !text.is_empty() || item.get("checks").is_some() {
                        let id = as_text(item.get("id"));
                        rows.push((if id.is_empty() { text.clone() } else { id }, text, item.clone()));
                    }
                }
            }
        }
    }
    if let Some(Value::List(items)) = document.get("locks") {
        for item in items {
            if item.as_map().is_none() { continue; }
            if as_text(item.get("character")) != name { continue; }
            let text = lock_text(item);
            if !text.is_empty() || item.get("checks").is_some() {
                let id = as_text(item.get("id"));
                rows.push((if id.is_empty() { text.clone() } else { id }, text, item.clone()));
            }
        }
    }
    let mut candidates = Vec::new();
    for (lock_id, text, row) in rows {
        if let Some(Value::List(checks)) = row.get("checks") {
            candidates.extend(explicit_checks(&lock_id, checks, row.get("severity")));
        } else if !text.is_empty() {
            candidates.extend(atomic_checks(name, &lock_id, &text, row.get("severity")));
        }
    }
    if let Some(Value::List(items)) = spec.get("board_checks") {
        for item in items {
            if item.as_map().is_none() { continue; }
            let question = as_text(item.get("question"));
            let id = as_text(item.get("id"));
            candidates.extend(explicit_checks(if id.is_empty() { &question } else { &id }, &[item.clone()], None));
        }
    }
    let mut questions = Vec::new();
    let mut seen: Vec<(String, usize)> = Vec::new();
    for check in candidates {
        let key = check.get("question").map(py_str).unwrap_or_default().to_lowercase();
        if check.get("error").is_some() {
            questions.push(check);
            continue;
        }
        if let Some((_, idx)) = seen.iter().find(|(k, _)| k == &key) {
            let first = questions[*idx].clone();
            if first.get("expect") != check.get("expect") {
                questions.push(invalid_check(
                    &check.get("lock_id").map(py_str).unwrap_or_default(),
                    &check.get("question").map(py_str).unwrap_or_default(),
                    &format!(
                        "the same question expects {} for lock '{}' and {} for lock '{}'",
                        first.get("expect").map(py_str).unwrap_or_default(),
                        first.get("lock_id").map(py_str).unwrap_or_default(),
                        check.get("expect").map(py_str).unwrap_or_default(),
                        check.get("lock_id").map(py_str).unwrap_or_default(),
                    ),
                ));
            } else if check.get("severity").and_then(|v| v.as_str()) == Some("block") {
                if let Value::Map(map) = &mut questions[*idx] {
                    map_set(map, "severity", Value::Str("block".into()));
                }
            }
        } else {
            seen.push((key, questions.len()));
            questions.push(check);
        }
    }
    questions
}

fn identity_threshold(document: &Value, spec: &Value, explicit: Option<&Value>) -> Value {
    let pack = spec.get("ref_pack").cloned().unwrap_or(Value::Map(vec![]));
    let gate = document.get("board_image_gate").cloned().unwrap_or(Value::Map(vec![]));
    let candidates = [
        ("--board-identity-threshold", explicit.cloned()),
        ("ref_pack.identity_threshold", pack.get("identity_threshold").cloned()),
        ("board_image_gate.identity_threshold", gate.get("identity_threshold").cloned()),
    ];
    for (source, raw) in candidates {
        let Some(raw) = raw else { continue };
        if matches!(raw, Value::Null) { continue; }
        let value = as_number_qc(Some(&raw));
        let Some(value) = value.filter(|v| *v > 0.0 && *v <= 1.0) else {
            return Value::Str(format!("{source} must be a number above 0 and at most 1"));
        };
        return if value.fract() == 0.0 { Value::Int(value as i64) } else { Value::Float(value) };
    }
    Value::Float(0.50)
}

fn hold_names(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(text)) if !text.trim().is_empty() => vec![text.trim().to_string()],
        Some(Value::List(items)) => items.iter().filter_map(|i| i.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}

fn lock_applies(document: &Value, frame: &Value, lock: &Value) -> bool {
    let owner = as_text(lock.get("character"));
    if !owner.is_empty() {
        let mode_absent = frame.get("cast").is_none() && frame.get("characters").is_none();
        let present = on_screen(frame, &[owner.clone()]);
        if !mode_absent && !present.iter().any(|n| n == &owner) {
            // on_screen with one name returns that name only if present or if nobody is named.
            let named = frame.get("cast").is_some() || matches!(frame.get("characters"), Some(Value::List(items)) if items.iter().any(|i| !py_str(i).trim().is_empty()));
            if named && !present.iter().any(|n| n == &owner) { return false; }
        }
    }
    let mut labels = Vec::new();
    if let Some(Value::List(frames)) = document.get("frames") {
        if let Some(index) = frames.iter().position(|item| item == frame) {
            let item = &frames[index];
            let id = match item.get("frame_id") {
                Some(Value::Str(s)) if !s.trim().is_empty() => s.trim().to_string(),
                _ => format!("frame-{:03}", index + 1),
            };
            labels.push(id);
            if let Some(Value::Str(shot)) = item.get("shot_id") {
                if !shot.trim().is_empty() { labels.push(shot.trim().to_string()); }
            }
        }
    }
    if labels.is_empty() {
        for key in ["frame_id", "shot_id"] {
            if let Some(Value::Str(s)) = frame.get(key) {
                if !s.trim().is_empty() { labels.push(s.trim().to_string()); }
            }
        }
    }
    let characters = match frame.get("cast").or_else(|| frame.get("characters")) {
        Some(Value::List(items)) => items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>(),
        _ => vec![],
    };
    let location = match call_hold_scope("shot_location", document, frame) {
        Value::Str(s) => s,
        _ => String::new(),
    };
    let view = match call_hold_scope("frame_view", document, frame) {
        Value::Str(s) => s,
        _ => String::new(),
    };
    let scope = lock.get("scope").cloned().unwrap_or(Value::Null);
    let locs = hold_names(scope.get("locations"));
    let shots = hold_names(scope.get("shots"));
    let chars = hold_names(scope.get("characters"));
    if !locs.is_empty() && !locs.iter().any(|n| n == &location) { return false; }
    if !shots.is_empty() && !shots.iter().any(|n| labels.iter().any(|l| l == n)) { return false; }
    if !chars.is_empty() && !chars.iter().any(|n| characters.iter().any(|c| c == n)) { return false; }
    let views = hold_names(lock.get("views"));
    if !views.is_empty() && !views.iter().any(|n| n == &view) { return false; }
    true
}

fn call_hold_scope(call: &str, document: &Value, frame: &Value) -> Value {
    let output = std::process::Command::new(sibling("hold_scope"))
        .args(["--call", call, "--json", &dumps_sorted_compact(&Value::Map(vec![
            ("document".into(), document.clone()),
            ("frame".into(), frame.clone()),
        ]))])
        .output();
    let Ok(output) = output else { return Value::Null };
    parse_json(String::from_utf8_lossy(&output.stdout).trim()).unwrap_or(Value::Null)
}

fn receipt_matches(document: &Value, frame: &Value, lock_id: &str, owner: Option<&str>) -> bool {
    let Some(receipt) = frame.get("board_receipt") else { return false };
    if receipt.get("status").and_then(|v| v.as_str()) != Some("PASS") || receipt.get("opt_out").map(|v| v.truthy()).unwrap_or(false) {
        return false;
    }
    let shot = frame.get("shot_id").or_else(|| frame.get("frame_id")).map(py_str).unwrap_or_default();
    let Some(Value::List(checks)) = receipt.get("checks") else { return false };
    if checks.is_empty() || checks.iter().any(|c| c.as_map().is_none() || !matches!(c.get("status").and_then(|v| v.as_str()), Some("PASS" | "WARN"))) {
        return false;
    }
    let matching: Vec<&Value> = checks.iter().filter(|c| {
        c.get("check").and_then(|v| v.as_str()) == Some("lock_detail")
            && c.get("lock_id").map(py_str).unwrap_or_default() == lock_id
            && (owner.is_none() || owner == c.get("character").and_then(|v| v.as_str()))
    }).collect();
    if matching.is_empty() || matching.iter().any(|c| c.get("status").and_then(|v| v.as_str()) != Some("PASS")) {
        return false;
    }
    let Some(config) = receipt.get("config") else { return false };
    let base = PathBuf::from(receipt.get("base_dir").and_then(|v| v.as_str()).unwrap_or(""));
    let Some(current) = binding(document, frame, &shot, &base, config) else { return false };
    if receipt.get("inputs") != Some(&current) { return false; }
    let digest = fingerprint(&Value::List(vec![current, Value::List(checks.clone())]));
    receipt.get("digest").and_then(|v| v.as_str()) == Some(digest.as_str())
}

fn binding(document: &Value, frame: &Value, shot: &str, base: &Path, config: &Value) -> Option<Value> {
    let path = board_source(frame, base)?;
    let board_hash = file_sha256(&path)?;
    let mut scoped = document.clone();
    let locks = match document.get("locks") {
        Some(Value::List(items)) => items.clone(),
        _ => vec![],
    };
    let kept: Vec<Value> = locks.into_iter().filter(|lock| lock.as_map().is_some() && lock_applies(document, frame, lock)).collect();
    if let Value::Map(map) = &mut scoped {
        map_set(map, "locks", Value::List(kept));
    }
    let mut names = Vec::new();
    if let Some(Value::Map(chars)) = scoped.get("characters") {
        names = chars.iter().map(|(k, _)| k.clone()).collect();
    }
    let cast = on_screen(frame, &names);
    let mut references = Vec::new();
    let mut questions = Vec::new();
    let mut thresholds = Vec::new();
    for name in &cast {
        let spec = scoped.get("characters").and_then(|c| c.get(name)).cloned().unwrap_or(Value::Map(vec![]));
        let views = identity_views(&spec, base);
        let mut hashes = Vec::new();
        for view in views {
            hashes.push(Value::Str(file_sha256(&view)?));
        }
        references.push((name.clone(), Value::List(vec![
            spec.get("ref_pack").cloned().unwrap_or(Value::Null),
            Value::List(hashes),
        ])));
        questions.push((name.clone(), Value::List(lock_questions(&scoped, name, &spec))));
        thresholds.push((name.clone(), identity_threshold(&scoped, &spec, config.get("threshold"))));
    }
    let mut current_frame = Vec::new();
    if let Some(map) = frame.as_map() {
        for (k, v) in map {
            if k != "board_receipt" && k != "board_evidence" {
                current_frame.push((k.clone(), v.clone()));
            }
        }
    }
    let answers = as_text(config.get("answers_path"));
    let answers_hash = if answers.is_empty() { Value::Null } else { Value::Str(file_sha256(&resolve_path(&answers, base))?) };
    Some(Value::Map(vec![
        ("answers_sha256".into(), answers_hash),
        ("version".into(), Value::Str("board-check/2".into())),
        ("shot".into(), Value::Str(shot.into())),
        ("board_sha256".into(), Value::Str(board_hash)),
        ("frame".into(), Value::Str(fingerprint(&Value::Map(current_frame)))),
        ("lock_set".into(), Value::Str(fingerprint(&Value::List(vec![Value::Map(questions), scoped.get("locks").cloned().unwrap_or(Value::Null)])))),
        ("ref_pack".into(), Value::Str(fingerprint(&Value::Map(references)))),
        ("configuration".into(), Value::Str(fingerprint(&Value::List(vec![
            config.clone(),
            Value::Map(thresholds),
            scoped.get("board_image_gate").cloned().unwrap_or(Value::Null),
        ])))),
    ]))
}

fn folded(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn refs_of(spec: &Value) -> Vec<Value> {
    match spec.get("references") {
        Some(Value::List(items)) => items.iter().filter(|i| i.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn attached(frame: &Value, refer: &Value, owner: &str) -> bool {
    matches!(call_lint("reference_attached", &Value::Map(vec![
        ("frame".into(), frame.clone()),
        ("ref".into(), refer.clone()),
        ("owner".into(), Value::Str(owner.into())),
    ])), Value::Bool(true))
}

fn declares_feature(declares: &[String], feature: &str) -> bool {
    matches!(call_lint("declares_feature", &Value::Map(vec![
        ("declares".into(), Value::List(declares.iter().cloned().map(Value::Str).collect())),
        ("feature".into(), Value::Str(feature.into())),
    ])), Value::Bool(true))
}

fn lock_feature(text: &str) -> Option<String> {
    let raw = text.trim();
    let lower = raw.to_lowercase();
    let mut body = raw.to_string();
    for prefix in ["character-lock", "identity-lock", "identity"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.trim_start().starts_with(':') {
                let idx = lower.find(':').unwrap();
                body = raw[idx + 1..].trim().to_string();
                break;
            }
        }
    }
    let lower_body = body.to_lowercase();
    let key = if let Some(rest) = lower_body.strip_prefix("no ") {
        body[body.len() - rest.len()..].trim().to_lowercase()
    } else if let Some(rest) = lower_body.strip_prefix("without ") {
        body[body.len() - rest.len()..].trim().to_lowercase()
    } else {
        return None;
    };
    let known = ["nose","eye","eyes","mouth","ear","ears","hair","lip","lips","teeth","eyebrow","eyebrows"];
    if known.contains(&key.as_str()) { return Some(key); }
    let first = key.split(' ').next().unwrap_or("");
    if known.contains(&first) { return Some(first.to_string()); }
    if key.is_empty() { None } else { Some(key) }
}

fn identity_positive(text: &str) -> bool {
    let raw = text.trim();
    if raw.is_empty() { return false; }
    let lower = raw.to_lowercase();
    let mut explicit = true;
    let mut body = raw.to_string();
    for prefix in ["character-lock", "identity-lock", "identity"] {
        if lower.starts_with(prefix) && lower[prefix.len()..].trim_start().starts_with(':') {
            let idx = lower.find(':').unwrap();
            body = raw[idx + 1..].trim().to_string();
            explicit = true;
            break;
        }
    }
    let lower_body = body.to_lowercase();
    if !(lower_body.starts_with("no ") || lower_body.starts_with("without ")) {
        return explicit && !body.trim().is_empty();
    }
    lock_feature(text).is_some()
}

fn reference_carries(document: &Value, frame: &Value, kind: &str, text: &str, character: Option<&str>, lock: Option<&Value>) -> bool {
    if kind == "identity" || kind == "wardrobe" {
        let Some(character) = character else { return false };
        let feature = lock_feature(text);
        let spec = document.get("characters").and_then(|c| c.get(character)).cloned().unwrap_or(Value::Map(vec![]));
        for refer in refs_of(&spec) {
            let applies = match refer.get("applies_to") {
                Some(Value::List(items)) => items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>(),
                _ => continue,
            };
            if applies != vec![character.to_string()] || !attached(frame, &refer, character) {
                continue;
            }
            let declares: Vec<String> = match refer.get("declares") {
                Some(Value::List(items)) => items.iter().map(py_str).collect(),
                _ => vec![],
            };
            if let Some(feature) = &feature {
                if declares_feature(&declares, feature) { continue; }
            }
            return true;
        }
        return false;
    }
    if kind != "light" && kind != "prop" { return false; }
    let mut targets = vec![folded(text)];
    if let Some(lock) = lock {
        for key in ["id", "positive"] {
            if let Some(Value::Str(v)) = lock.get(key) {
                if !v.trim().is_empty() { targets.push(folded(v)); }
            }
        }
    }
    let mut refs = Vec::new();
    if let Some(Value::Map(chars)) = document.get("characters") {
        for (owner, spec) in chars {
            for refer in refs_of(spec) { refs.push((owner.clone(), refer)); }
        }
    }
    if let Some(location) = document.get("location") {
        if let Some(Value::List(items)) = location.get("references") {
            for refer in items {
                if refer.as_map().is_some() { refs.push((String::new(), refer.clone())); }
            }
        }
    }
    for (owner, refer) in refs {
        if !attached(frame, &refer, &owner) { continue; }
        let Some(Value::List(declares)) = refer.get("declares") else { continue };
        for item in declares {
            if targets.iter().any(|t| t == &folded(&py_str(item))) { return true; }
        }
    }
    false
}

fn positive_kind(kind: &str, text: &str, lock: Option<&Value>) -> bool {
    if let Some(lock) = lock {
        if let Some(Value::Str(positive)) = lock.get("positive") {
            if !positive.trim().is_empty() { return true; }
        }
    }
    if kind == "wardrobe" || kind == "prop" { return true; }
    if kind == "identity" { return identity_positive(text); }
    false
}

fn carrier_for(document: &Value, frame: &Value, kind: &str, text: &str, character: Option<&str>, lock: Option<&Value>) -> Value {
    let mut lock_id = text.to_string();
    if let Some(lock) = lock {
        if let Some(Value::Str(ident)) = lock.get("id") {
            if !ident.trim().is_empty() { lock_id = ident.trim().to_string(); }
        }
    }
    if start_carries(frame) {
        let (status, evidence, code, detail) = image_status(frame, &lock_id, text, lock);
        if status != "contradicted" && receipt_matches(document, frame, &lock_id, character) {
            return carrier_record(&lock_id, "start_frame", Some("board_receipt"), "verified", None, None);
        }
        if status == "contradicted" {
            return carrier_record(&lock_id, "contradicted", evidence.as_deref(), "contradicted", code.as_deref(), detail.as_deref());
        }
        return carrier_record(&lock_id, "unverified", evidence.as_deref(), "unverified", Some("BOARD_LOCK_UNVERIFIED"), None);
    }
    if reference_carries(document, frame, kind, text, character, lock) {
        return carrier_record(&lock_id, "reference", Some("reference"), "verified", None, None);
    }
    if positive_kind(kind, text, lock) {
        return carrier_record(&lock_id, "prompt_positive", Some("prompt"), "verified", None, None);
    }
    carrier_record(&lock_id, "prompt_negative_only", None, "unverified", None, None)
}

fn warning_row(code: &str, shot: &str, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), Value::Str(shot.into())),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn prep_effects(document: &Value, frames: &[Value]) -> (Vec<Value>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        if frame.get("board_measurements").is_none() && frame.get("board_evidence").is_none() {
            continue;
        }
        let shot = frame_id(frame, offset + 1);
        let report = score_board(&Value::Map(vec![
            ("id".into(), Value::Str(shot.clone())),
            ("ask".into(), frame.get("ask").cloned().unwrap_or(Value::Map(vec![]))),
            ("frames".into(), Value::List(vec![frame.clone()])),
        ]));
        for defect in rows(report.get("defects")) {
            let code = defect.get("warning_code").or_else(|| defect.get("defect_code")).map(py_str).unwrap_or_else(|| "BOARD".into());
            if code == "crop_line" || code == "BOARD_LOCK_CONTRADICTED" || matches!(defect.get("blocks"), Some(Value::Bool(true))) {
                errors.push(format!("{code} shot {shot}"));
            } else {
                warnings.push(warning_row(&code, &shot, &format!("{code} on {shot}"), "fix the board before spend"));
            }
        }
        for lock in rows(document.get("locks")) {
            let kind = lock.get("kind").map(py_str).filter(|s| !s.is_empty()).unwrap_or_else(|| "lock".into());
            let text = lock.get("negative").or_else(|| lock.get("positive")).or_else(|| lock.get("id")).map(py_str).unwrap_or_default();
            let record = carrier_for(document, frame, &kind, &text, None, Some(&lock));
            if record.get("status").and_then(|v| v.as_str()) == Some("contradicted") {
                let code = record.get("code").map(py_str).unwrap_or_else(|| "BOARD_LOCK_CONTRADICTED".into());
                let mut message = format!("{code} shot {shot}");
                if let Some(Value::Str(detail)) = record.get("detail") {
                    message = format!("{message} {detail}");
                }
                errors.push(message);
            } else if record.get("code").and_then(|v| v.as_str()) == Some("BOARD_LOCK_UNVERIFIED") {
                warnings.push(warning_row(
                    "BOARD_LOCK_UNVERIFIED",
                    &shot,
                    &format!("start frame on {shot} has no image evidence"),
                    "verify the board or use refs-only",
                ));
            }
        }
    }
    (warnings, errors)
}

fn blocks_video_packet(document: &Value, frames: &[Value]) -> Value {
    let (_warnings, errors) = prep_effects(document, frames);
    if errors.is_empty() {
        return Value::Map(vec![
            ("status".into(), Value::Str("PROPOSED".into())),
            ("authority".into(), Value::Str("PROPOSED".into())),
            ("blocks_packet".into(), Value::Bool(false)),
            ("errors".into(), Value::List(vec![])),
        ]);
    }
    Value::Map(vec![
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("authority".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("blocks_packet".into(), Value::Bool(true)),
        ("code".into(), Value::Str(errors[0].split_whitespace().next().unwrap_or("").into())),
        ("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())),
    ])
}

fn find_case(document: &Value, case_id: &str) -> Option<Value> {
    rows(document.get("cases")).into_iter().find(|item| item.get("id").map(py_str).unwrap_or_default() == case_id)
}

fn main() {
    let argv = args();
    if flag_value(&argv, "--call").as_deref() == Some("prep") {
        let raw = flag_value(&argv, "--json").unwrap_or_else(|| "{}".into());
        let document = parse_json(&raw).unwrap_or(Value::Map(vec![]));
        println!("{}", dumps_ascii(&harness_prep(&document), 0));
        return;
    }
    if flag_value(&argv, "--call").as_deref() == Some("receipt") {
        let raw = flag_value(&argv, "--json").unwrap_or_else(|| "{}".into());
        let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
        let document = payload.get("document").cloned().unwrap_or(Value::Map(vec![]));
        let frame = payload.get("frame").cloned().unwrap_or(Value::Map(vec![]));
        let lock_id = payload.get("lock_id").and_then(|v| v.as_str()).unwrap_or("");
        let owner = payload.get("character").and_then(|v| v.as_str());
        println!("{}", if receipt_matches(&document, &frame, lock_id, owner) { "true" } else { "false" });
        return;
    }
    if flag_value(&argv, "--call").as_deref() == Some("carrier") {
        let raw = flag_value(&argv, "--json").unwrap_or_else(|| "{}".into());
        let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
        let document = payload.get("document").cloned().unwrap_or(Value::Map(vec![]));
        let frame = payload.get("frame").cloned().unwrap_or(Value::Map(vec![]));
        let lock = payload.get("lock").cloned();
        let character = payload.get("character").and_then(|v| v.as_str());
        let record = carrier_for(
            &document,
            &frame,
            payload.get("kind").and_then(|v| v.as_str()).unwrap_or("lock"),
            payload.get("text").and_then(|v| v.as_str()).unwrap_or(""),
            character,
            lock.as_ref(),
        );
        println!("{}", dumps_ascii(&record, 0));
        return;
    }
    if flag_present(&argv, "-h") || flag_present(&argv, "--help") {
        print!("{}", help_text());
        return;
    }
    let mut input = None;
    let mut case = None;
    let mut out = None;
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--input" => { i += 1; if i >= argv.len() { usage_error("argument --input: expected one argument"); } input = Some(argv[i].clone()); }
            "--case" => { i += 1; if i >= argv.len() { usage_error("argument --case: expected one argument"); } case = Some(argv[i].clone()); }
            "--out" => { i += 1; if i >= argv.len() { usage_error("argument --out: expected one argument"); } out = Some(argv[i].clone()); }
            other => {
                if input.is_none() { usage_error("the following arguments are required: --input"); }
                usage_error(&format!("unrecognized arguments: {other}"));
            }
        }
        i += 1;
    }
    let Some(input) = input else { usage_error("the following arguments are required: --input") };
    let document = match load_mapping(&input) {
        Ok(value) => value,
        Err(err) => {
            println!("{}", dumps_ascii(&Value::Map(vec![
                ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
                ("message".into(), Value::Str(err)),
            ]), 0));
            std::process::exit(2);
        }
    };
    let chosen = if let Some(case_id) = case {
        match find_case(&document, &case_id) {
            Some(found) => found,
            None => {
                println!("{}", dumps_ascii(&Value::Map(vec![
                    ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
                    ("message".into(), Value::Str("case is missing".into())),
                ]), 0));
                std::process::exit(2);
            }
        }
    } else {
        document
    };
    let report = score_board(&chosen);
    let text = dumps_ascii(&report, 0);
    if let Some(path) = out {
        if let Err(err) = write_text_bounded(&path, &format!("{text}\n"), None) {
            eprintln!("{err}");
            std::process::exit(2);
        }
    }
    println!("{text}");
    std::process::exit(if report.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") { 2 } else { 0 });
}

#[allow(dead_code)]
fn harness_prep(document: &Value) -> Value {
    let frames = rows(document.get("frames"));
    let (warnings, errors) = prep_effects(document, &frames);
    Value::Map(vec![
        ("warnings".into(), Value::List(warnings)),
        ("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())),
        ("packet".into(), blocks_video_packet(document, &rows(document.get("frames")))),
    ])
}
