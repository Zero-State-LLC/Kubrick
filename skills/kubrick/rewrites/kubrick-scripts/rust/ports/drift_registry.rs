include!("../common.rs");
include!("../schema.rs");

fn module_present(name: &str) -> bool {
    std::process::Command::new("python3")
        .args(["-c", &format!("import {name}")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn dependency_abort(module: &str) -> ! {
    let package = if module == "yaml" { "PyYAML" } else { module };
    let message = format!("{package} is required; install it with `python3 -m pip install -r requirements.txt`");
    let json = matches!(env::var("KUBRICK_DIAGNOSTICS").unwrap_or_default().to_lowercase().as_str(), "json" | "1" | "true");
    if json {
        let payload = Value::Map(vec![
            ("schema_version".into(), Value::Str("1.0.0".into())),
            ("status".into(), Value::Str("DEPENDENCY_UNAVAILABLE".into())),
            ("code".into(), Value::Str("DEPENDENCY_MISSING".into())),
            ("exit_code".into(), Value::Int(4)),
            ("message".into(), Value::Str(message)),
            ("reason_vector".into(), Value::List(vec![Value::Str("DEPENDENCY_MISSING".into())])),
            ("context".into(), Value::Map(vec![
                ("package".into(), Value::Str(package.into())),
                ("module".into(), Value::Str(module.into())),
                ("install".into(), Value::Str("python3 -m pip install -r requirements.txt".into())),
            ])),
            ("recoverable".into(), Value::Bool(true)),
        ]);
        eprintln!("{}", dumps_sorted_compact(&payload));
    } else {
        eprintln!("{message}");
    }
    std::process::exit(4);
}

fn text_items(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Some(Value::List(items)) => items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}

fn as_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn as_float(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Bool(_)) | None | Some(Value::Null) => None,
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        Some(Value::Str(s)) => s.parse().ok(),
        _ => None,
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

fn planned_duration(frame: &Value) -> f64 {
    for key in ["duration_seconds", "durationSeconds", "duration"] {
        if let Some(parsed) = as_float(frame_field(frame, key)) {
            return parsed;
        }
    }
    8.0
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

fn join_mitigations(items: &[String], failed: &[String]) -> String {
    let kept: Vec<String> = items.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let mut text = if kept.is_empty() {
        String::new()
    } else if kept.len() == 1 {
        kept[0].clone()
    } else {
        format!("{}, or {}", kept[..kept.len() - 1].join(", "), kept[kept.len() - 1])
    };
    let failed_kept: Vec<String> = failed.iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if !failed_kept.is_empty() {
        text = format!("{text}; failed mitigations: {}", failed_kept.join(", "));
    }
    text
}

fn parse_iso_date(value: Option<&Value>) -> Option<(i32, u32, u32)> {
    let Value::Str(raw) = value? else { return None };
    let text = raw.trim();
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return None;
    }
    let year: i32 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    let day: u32 = parts[2].parse().ok()?;
    if !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let mdays = [0, 31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if day > mdays[month as usize] {
        return None;
    }
    Some((year, month, day))
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i32 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i32 - 719468
}

fn py_repr_value(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => if n.fract() == 0.0 { format!("{n:.1}") } else { format!("{n}") },
        Value::Str(s) => s.clone(),
        _ => py_str(v),
    }
}

fn first_schema_message(instance: &Value, schema: &Value, schema_path: &Path) -> Option<String> {
    let mut errors = Vec::new();
    let mut loaded = Vec::new();
    let dir = schema_path.parent().unwrap_or(Path::new("."));
    validate_schema(instance, schema, schema, dir, &mut loaded, &mut Vec::new(), &mut errors);
    errors.first().map(|e| e.message.clone())
}

fn load_registry(path: Option<&str>) -> Result<Value, String> {
    if !module_present("yaml") {
        dependency_abort("yaml");
    }
    if !module_present("jsonschema") {
        dependency_abort("jsonschema");
    }
    let root = skill_root();
    let target = path.map(PathBuf::from).unwrap_or_else(|| root.join("assets/drift/known_drift.yaml"));
    let schema_path = root.join("schemas/drift-registry.schema.json");
    let text = fs::read_to_string(&target).map_err(|e| e.to_string())?;
    let loaded = parse_yaml(&text).map_err(|e| e.to_string())?;
    let schema = parse_json(&fs::read_to_string(&schema_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if loaded.as_map().is_none() {
        return Err("drift registry must be an object".into());
    }
    if let Some(message) = first_schema_message(&loaded, &schema, &schema_path) {
        return Err(format!("drift registry schema invalid: {message}"));
    }
    let Some(Value::List(entries)) = loaded.get("entries") else {
        return Err("drift registry entries must be a list".into());
    };
    for item in entries {
        if item.as_map().is_none() {
            return Err("drift entry must be an object".into());
        }
        if parse_iso_date(item.get("observed_on")).is_none() {
            return Err(format!(
                "drift entry {} observed_on {} is not a calendar date",
                item.get("id").map(py_repr_value).unwrap_or_else(|| "None".into()),
                item.get("observed_on").map(py_repr_value).unwrap_or_else(|| "None".into())
            ));
        }
        let Some(trigger) = item.get("trigger").filter(|v| v.as_map().is_some()) else {
            return Err(format!("drift entry {} trigger must be an object", item.get("id").map(py_repr_value).unwrap_or_else(|| "None".into())));
        };
        if trigger.get("kind").and_then(|v| v.as_str()) == Some("missing_reference") && as_text(trigger.get("feature")).is_empty() {
            return Err(format!("drift entry {} missing_reference requires feature", item.get("id").map(py_repr_value).unwrap_or_else(|| "None".into())));
        }
    }
    Ok(loaded)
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
    let mut i = 0;
    while i + needle.len() <= folded.len() {
        if folded[i..].starts_with(&needle) && word_at(&folded, i, needle.len()) {
            return true;
        }
        i += 1;
    }
    false
}

fn present_characters(frame: &Value) -> Option<Vec<String>> {
    match frame_field(frame, "characters") {
        Some(Value::List(items)) => Some(items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()),
        _ => None,
    }
}

fn wardrobe_text(table: &[(String, Value)], frame: &Value, character: &str, present: &[String]) -> Option<String> {
    let override_v = frame_field(frame, "wardrobe");
    if let Some(Value::Str(text)) = override_v {
        if !text.trim().is_empty() && present.len() == 1 {
            return Some(text.trim().to_string());
        }
    }
    if let Some(Value::Map(_)) = override_v {
        if let Some(Value::Str(value)) = override_v.and_then(|v| v.get(character)) {
            if !value.trim().is_empty() {
                return Some(value.trim().to_string());
            }
        }
    }
    let spec = table.iter().find(|(n, _)| n == character).map(|(_, v)| v)?;
    match spec.get("wardrobe") {
        Some(Value::Str(base)) if !base.trim().is_empty() => Some(base.trim().to_string()),
        _ => None,
    }
}

fn action_text(frame: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["action", "prompt"] {
        if let Some(Value::Str(value)) = frame_field(frame, key) {
            if !value.trim().is_empty() {
                parts.push(value.clone());
            }
        }
    }
    if let Some(Value::Map(nodes)) = frame.get("node_states") {
        for (_, value) in nodes {
            let text = py_str(value);
            if !text.trim().is_empty() {
                parts.push(text);
            }
        }
    }
    parts.join(" ")
}

fn has_motion(text: &str) -> bool {
    ["stand", "stands", "standing", "jump", "jumps", "jumping", "spring", "springs", "springing", "run", "runs", "running", "turn", "turns", "turning"]
        .iter()
        .any(|verb| has_word(text, verb))
}

fn is_plain_top(wardrobe: &str) -> bool {
    let text = wardrobe.to_lowercase();
    if !text.contains("plain") && !text.contains("solid") {
        return false;
    }
    let logo = has_word(&text, "logo");
    let plain_logo = ["no logo", "no a logo", "without logo", "without a logo"].iter().any(|p| {
        text.find(p).map(|at| word_at(&text, at, p.len()) || (at == 0 || !text.as_bytes()[at - 1].is_ascii_alphanumeric()) && (at + p.len() == text.len() || !text.as_bytes()[at + p.len()].is_ascii_alphanumeric())).unwrap_or(false)
    });
    !(logo && !plain_logo)
}

fn drift_warnings(document: &Value, frames: &[Value], provider: &str, effect: &str) -> Vec<Value> {
    let mut found = Vec::new();
    let table = characters_of(document);
    let name = provider.trim().to_lowercase();
    for (offset, frame) in frames.iter().enumerate() {
        let present = present_characters(frame).unwrap_or_default();
        if present.is_empty() || !has_motion(&action_text(frame)) {
            continue;
        }
        let shot = frame_id(frame, offset + 1);
        for character in present.clone() {
            if let Some(text) = wardrobe_text(&table, frame, &character, &present) {
                if is_plain_top(&text) {
                    found.push(warning_row(
                        "KNOWN_DRIFT",
                        Some(&shot),
                        &format!("{character} on {shot} matches plain top + motion and can show {effect}"),
                        "use a start frame that already shows the plain top in the moving pose, retouch after generation, or accept the drift",
                        None,
                    ));
                }
            }
        }
    }
    let _ = name;
    found
}

fn ref_ids(refer: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for key in ["path", "mediaObjectId"] {
        if let Some(Value::Str(value)) = refer.get(key) {
            if !value.trim().is_empty() {
                found.push(value.trim().to_string());
            }
        }
    }
    found
}

fn reference_attached(frame: &Value, refer: &Value, owner: &str) -> bool {
    if let Some(Value::List(images)) = frame_field(frame, "reference_images") {
        let names: Vec<String> = images.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if !names.is_empty() {
            return ref_ids(refer).iter().any(|id| names.iter().any(|n| n == id));
        }
    }
    let (_mode, present) = screen_mode(frame);
    present.iter().any(|n| n == owner)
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

fn close_size(frame: &Value) -> bool {
    let Some(camera) = frame_field(frame, "camera").filter(|v| v.as_map().is_some()) else { return false };
    let Some(Value::Str(size)) = camera.get("size") else { return false };
    if size.trim().is_empty() {
        return false;
    }
    let token = norm_size(size);
    ["ecu", "xcu", "cu", "close", "close up", "closeup", "extreme close up"].iter().any(|s| *s == token)
        || token.contains("close up")
        || token.contains("extreme close")
}

fn close_text(text: &str) -> bool {
    let folded = text.to_lowercase();
    for word in ["ecu", "xcu", "closeup"] {
        if has_word(&folded, word) {
            return true;
        }
    }
    // close-up, close up, extreme close-up, extreme close up
    let bytes = folded.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if folded[i..].starts_with("extreme") {
            let rest = folded[i + 7..].trim_start();
            if rest.starts_with("close") {
                let after = rest[5..].trim_start_matches(|c| c == ' ' || c == '-');
                if after.starts_with("up") && (after.len() == 2 || !after.as_bytes()[2].is_ascii_alphanumeric()) {
                    return true;
                }
            }
        }
        if folded[i..].starts_with("close") {
            let rest = &folded[i + 5..];
            let trimmed = rest.trim_start_matches(|c| c == ' ' || c == '-');
            if trimmed.starts_with("up") && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
                let end = i + 5 + (rest.len() - trimmed.len()) + 2;
                if end == folded.len() || !folded.as_bytes()[end].is_ascii_alphanumeric() {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn close_framing(frame: &Value) -> bool {
    close_text(&blob(frame)) || close_size(frame)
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
    ["startle", "startles", "startled", "startling", "jump", "jumps", "jumped", "jumping"].iter().any(|w| has_word(&text, w))
}

fn snap_move(text: &str) -> bool {
    let folded = text.to_lowercase();
    let patterns = [
        "snap pan", "snap-pan", "snappan", "whip pan", "whip-pan", "whippan",
        "snaps pan", "snap pans", "whip pans", "whips pan",
        "snap tilt", "whip tilt", "snap zoom", "whip zoom",
        "camera snap", "camera snaps", "camera whip", "camera whips",
        "camera snapped", "camera whipped",
    ];
    if patterns.iter().any(|p| folded.contains(p)) {
        return true;
    }
    // broader: snap/whip verb near pan/tilt/zoom
    for verb in ["snap", "snaps", "snapped", "snapping", "whip", "whips", "whipped", "whipping"] {
        if let Some(at) = folded.find(verb) {
            let rest = folded[at + verb.len()..].trim_start_matches(|c| c == ' ' || c == '-');
            if rest.starts_with("pan") || rest.starts_with("tilt") || rest.starts_with("zoom") {
                return true;
            }
        }
    }
    false
}

fn snap_whip(frame: &Value) -> bool {
    if let Some(Value::Str(action)) = frame_field(frame, "action") {
        if snap_move(action) {
            return true;
        }
    }
    let Some(camera) = frame_field(frame, "camera").filter(|v| v.as_map().is_some()) else { return false };
    match camera.get("move") {
        Some(Value::Str(mv)) => {
            ["snap pan", "whip pan", "snap", "snaps", "whip", "whips", "whipped", "whipping"].iter().any(|w| has_word(mv, w) || mv.to_lowercase().contains("snap") || mv.to_lowercase().contains("whip"))
                && (has_word(mv, "snap") || has_word(mv, "snaps") || has_word(mv, "whip") || has_word(mv, "whips") || has_word(mv, "whipped") || has_word(mv, "whipping") || mv.to_lowercase().contains("snap") || mv.to_lowercase().contains("whip"))
        }
        _ => false,
    }
}

fn explicit_flicker(frame: &Value) -> bool {
    let text = blob(frame);
    if has_word(&text, "flicker") || has_word(&text, "flickers") || has_word(&text, "flickering") || text.to_lowercase().contains("blackout") || text.to_lowercase().contains("black-out") || text.to_lowercase().contains("black out") {
        return true;
    }
    text_items(frame_field(frame, "apply_techniques")).iter().any(|item| {
        let folded = item.to_lowercase();
        folded.contains("flicker") || folded.contains("blackout") || folded.contains("black-out")
    })
}

fn names_of(frame: Option<&Value>) -> Option<Vec<String>> {
    let frame = frame?;
    match frame_field(frame, "characters") {
        Some(Value::List(items)) => Some(items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()),
        _ => None,
    }
}

fn prior_frame<'a>(source: &str, frames: &'a [Value]) -> Option<&'a Value> {
    frames.iter().enumerate().find(|(i, item)| frame_id(item, i + 1) == source).map(|(_, item)| item)
}

fn cleared_keep_names(frame: &Value, frames: &[Value], document: &Value) -> Vec<String> {
    let mut keep = text_items(frame_field(frame, "keep"));
    keep.extend(text_items(document.get("keep")));
    let mut ordered = Vec::new();
    for name in keep {
        if !ordered.iter().any(|n| n == &name) {
            ordered.push(name);
        }
    }
    if ordered.is_empty() || !explicit_flicker(frame) {
        return vec![];
    }
    let Some(current) = names_of(Some(frame)) else { return vec![] };
    let before = chain_source(frame).and_then(|source| names_of(prior_frame(&source, frames)));
    if let Some(before) = before {
        ordered.into_iter().filter(|name| before.iter().any(|b| b == name) && !current.iter().any(|c| c == name)).collect()
    } else {
        ordered.into_iter().filter(|name| !current.iter().any(|c| c == name)).collect()
    }
}

fn extended_hits(kind: &str, document: &Value, frames: &[Value]) -> Option<Vec<(usize, Option<String>)>> {
    match kind {
        "close_framing" => Some(frames.iter().enumerate().filter(|(_, f)| close_framing(f)).map(|(i, _)| (i, None)).collect()),
        "dim_practical" => Some(frames.iter().enumerate().filter(|(_, f)| dim_practical(f)).map(|(i, _)| (i, None)).collect()),
        "startle_action" => Some(frames.iter().enumerate().filter(|(_, f)| startle(f)).map(|(i, _)| (i, None)).collect()),
        "chained_snap" => Some(frames.iter().enumerate().filter(|(_, f)| chain_source(f).is_some() && snap_whip(f)).map(|(i, _)| (i, None)).collect()),
        "flicker_keep" => {
            let mut found = Vec::new();
            for (index, frame) in frames.iter().enumerate() {
                for name in cleared_keep_names(frame, frames, document) {
                    found.push((index, Some(name)));
                }
            }
            Some(found)
        }
        _ => None,
    }
}

fn warn_entry(entry: &Value, shot: &str, character: Option<&str>) -> Value {
    let effect = entry.get("effect").map(py_str).unwrap_or_default();
    let ident = entry.get("id").map(py_str).unwrap_or_default();
    let message = if let Some(character) = character {
        format!("{character} on {shot} matches {ident} and can show {effect}")
    } else {
        format!("{shot} matches {ident}: {effect}")
    };
    let mut row = warning_row(
        "KNOWN_DRIFT",
        Some(shot),
        &message,
        &join_mitigations(&text_items(entry.get("mitigations")), &text_items(entry.get("failed_mitigations"))),
        character,
    );
    if let Value::Map(map) = &mut row {
        if let Some(Value::Str(evidence)) = entry.get("evidence") {
            if !evidence.trim().is_empty() {
                map_set(map, "evidence", Value::Str(evidence.clone()));
            }
        }
        if let Some(observed) = entry.get("observed_on") {
            if !matches!(observed, Value::Null) {
                map_set(map, "observed_on", Value::Str(py_str(observed)));
            }
        }
    }
    row
}

fn owns_feature(document: &Value, character: &str, feature: &str) -> bool {
    let folded = feature.to_lowercase();
    if let Some((_, spec)) = characters_of(document).into_iter().find(|(n, _)| n == character) {
        for lock in text_items(spec.get("character_locks")) {
            if lock.to_lowercase().contains(&folded) {
                return true;
            }
        }
    }
    let Some(Value::List(raw)) = document.get("locks") else { return false };
    for item in raw {
        if item.as_map().is_none() || item.get("character").map(py_str).unwrap_or_default() != character {
            continue;
        }
        for key in ["negative", "positive", "text"] {
            if let Some(Value::Str(value)) = item.get(key) {
                if value.to_lowercase().contains(&folded) {
                    return true;
                }
            }
        }
    }
    false
}

fn declared_paths(spec: &Value) -> Vec<String> {
    let mut found = Vec::new();
    let Some(Value::List(raw)) = spec.get("references") else { return found };
    for refer in raw {
        if refer.as_map().is_none() {
            continue;
        }
        for key in ["path", "mediaObjectId"] {
            if let Some(Value::Str(value)) = refer.get(key) {
                if !value.trim().is_empty() {
                    found.push(value.trim().to_string());
                }
            }
        }
    }
    found
}

fn present(frame: &Value) -> Vec<String> {
    let (mode, names) = screen_mode(frame);
    if mode == "absent" { vec![] } else { names }
}

fn match_entry(entry: &Value, document: &Value, frames: &[Value], provider: &str) -> Vec<Value> {
    let kind = entry.get("trigger").and_then(|t| t.get("kind")).and_then(|v| v.as_str()).unwrap_or("");
    if let Some(hits) = extended_hits(kind, document, frames) {
        return hits.into_iter().map(|(index, character)| warn_entry(entry, &frame_id(&frames[index], index + 1), character.as_deref())).collect();
    }
    if kind == "plain_top_motion" {
        let effect = entry.get("effect").map(py_str).filter(|s| !s.is_empty()).unwrap_or_else(|| "known wardrobe drift".into());
        return drift_warnings(document, frames, provider, &effect);
    }
    if kind == "missing_reference" {
        let feature = as_text(entry.get("trigger").and_then(|t| t.get("feature")));
        let mut found = Vec::new();
        for (offset, frame) in frames.iter().enumerate() {
            let shot = frame_id(frame, offset + 1);
            let listed = text_items(frame_field(frame, "reference_images"));
            for character in present(frame) {
                let Some((_, spec)) = characters_of(document).into_iter().find(|(n, _)| n == &character) else { continue };
                if !owns_feature(document, &character, &feature) {
                    continue;
                }
                if declared_paths(&spec).iter().any(|p| listed.iter().any(|l| l == p)) {
                    continue;
                }
                found.push(warn_entry(entry, &shot, Some(&character)));
            }
        }
        return found;
    }
    if kind == "character_reference_bleed" {
        let minimum = match entry.get("trigger").and_then(|t| t.get("min_characters")) {
            Some(Value::Int(n)) => *n as usize,
            _ => 2,
        };
        let mut found = Vec::new();
        for (offset, frame) in frames.iter().enumerate() {
            if present(frame).len() < minimum {
                continue;
            }
            let attached = characters_of(document).iter().any(|(owner, spec)| {
                let Some(Value::List(refs)) = spec.get("references") else { return false };
                refs.iter().any(|refer| {
                    if refer.as_map().is_none() {
                        return false;
                    }
                    let role = refer.get("role").map(py_str).unwrap_or_else(|| "character".into());
                    let role = {
                        let t = role.trim().to_lowercase();
                        if t.is_empty() { "character".into() } else { t }
                    };
                    role == "character" && reference_attached(frame, refer, owner)
                })
            });
            if attached {
                found.push(warn_entry(entry, &frame_id(frame, offset + 1), None));
            }
        }
        return found;
    }
    if kind == "location_reference" {
        let refs = document.get("location").and_then(|l| l.get("references"));
        let has = matches!(refs, Some(Value::List(items)) if !items.is_empty());
        if !has || frames.is_empty() {
            return vec![];
        }
        return vec![warn_entry(entry, &frame_id(&frames[0], 1), None)];
    }
    if kind == "chained_start" {
        return frames.iter().enumerate().filter(|(_, f)| chain_source(f).is_some()).map(|(i, f)| warn_entry(entry, &frame_id(f, i + 1), None)).collect();
    }
    if kind == "short_multi_shot" {
        let caps = capabilities_for_document(provider, document);
        if !matches!(caps.get("is_multi_shot_single_clip"), Some(Value::Bool(true))) || frames.len() < 2 {
            return vec![];
        }
        let limit = short_beat_threshold(&caps, document);
        return frames.iter().enumerate().filter(|(_, f)| planned_duration(f) <= limit).map(|(i, f)| warn_entry(entry, &frame_id(f, i + 1), None)).collect();
    }
    vec![]
}

fn text_field(source: Option<&Value>, key: &str) -> Option<String> {
    match source?.get(key) {
        Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn default_model(provider: &str) -> Option<String> {
    if !module_present("jsonschema") {
        return None;
    }
    let root = skill_root();
    let loaded = parse_yaml(&fs::read_to_string(root.join("assets/models/capabilities.yaml")).ok()?).ok()?;
    text_field(loaded.get("providers").and_then(|p| p.get(provider)), "default_model")
}

fn capabilities_for_document(provider: &str, document: &Value) -> Value {
    let name = {
        let n = provider.trim().to_lowercase();
        if n.is_empty() { "generic".into() } else { n }
    };
    let mut base = if name == "keyframe" {
        Value::Map(vec![
            ("is_multi_shot_single_clip".into(), Value::Bool(true)),
            ("short_beat_threshold_seconds".into(), Value::Float(2.0)),
        ])
    } else {
        Value::Map(vec![])
    };
    if !module_present("jsonschema") {
        return base;
    }
    let root = skill_root();
    let Ok(text) = fs::read_to_string(root.join("assets/models/capabilities.yaml")) else { return base };
    let Ok(loaded) = parse_yaml(&text) else { return base };
    let Some(record) = loaded.get("providers").and_then(|p| p.get(&name)) else { return base };
    let model = text_field(Some(document), "model").or_else(|| text_field(Some(record), "default_model"));
    let Some(model) = model else { return base };
    let Some(Value::List(blocks)) = record.get("models").and_then(|m| m.get(&model)).and_then(|s| s.get("blocks")) else { return base };
    let mode = text_field(Some(document), "input_mode");
    let mut plain = Vec::new();
    let mut modal = Vec::new();
    for block in blocks {
        if text_field(Some(block), "input_mode").is_none() {
            plain.push(block.clone());
        } else if mode.as_ref().is_some_and(|m| text_field(Some(block), "input_mode").as_ref() == Some(m)) {
            modal.push(block.clone());
        }
    }
    if let Value::Map(map) = &mut base {
        for group in [plain, modal] {
            for source in ["vendor_claim", "observed"] {
                for block in &group {
                    if block.get("source").and_then(|v| v.as_str()) != Some(source) {
                        continue;
                    }
                    if let Some(items) = block.as_map() {
                        for (key, value) in items {
                            if ["source", "verified_on", "input_mode", "max_references", "native_audio"].contains(&key.as_str()) {
                                continue;
                            }
                            if map.iter().any(|(k, _)| k == key) {
                                map_set(map, key, value.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    base
}

fn short_beat_threshold(caps: &Value, document: &Value) -> f64 {
    if let Some(parsed) = as_float(document.get("short_beat_threshold_seconds")) {
        return parsed;
    }
    as_float(caps.get("short_beat_threshold_seconds")).unwrap_or(2.0)
}

fn today() -> (i32, u32, u32) {
    let output = std::process::Command::new("python3").args(["-c", "from datetime import date; d=date.today(); print(f'{d.year:04d}-{d.month:02d}-{d.day:02d}')"]).output().ok();
    let text = output.and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    parse_iso_date(Some(&Value::Str(text.trim().to_string()))).unwrap_or((1970, 1, 1))
}

fn registry_warnings(document: &Value, frames: &[Value], provider: &str, as_of: Option<&Value>, max_age: Option<&Value>, model: Option<&str>, path: Option<&str>) -> Result<Value, String> {
    let loaded = load_registry(path)?;
    let chosen = if let Some(model) = model.map(str::trim).filter(|s| !s.is_empty()) {
        model.to_string()
    } else {
        let named = as_text(document.get("model"));
        if !named.is_empty() {
            named
        } else {
            default_model(&{
                let n = provider.trim().to_lowercase();
                if n.is_empty() { "generic".into() } else { n }
            }).unwrap_or_default()
        }
    };
    let when = parse_iso_date(as_of).or_else(|| parse_iso_date(document.get("as_of"))).unwrap_or_else(today);
    let age = match max_age {
        Some(Value::Int(n)) => *n,
        _ => match document.get("drift_max_age_days") {
            Some(Value::Int(n)) if *n >= 0 => *n,
            _ => 180,
        },
    };
    let mut found = Vec::new();
    let mut stale = Vec::new();
    let entries = match loaded.get("entries") {
        Some(Value::List(items)) => items.clone(),
        _ => vec![],
    };
    for entry in entries {
        if entry.get("model").map(py_str).unwrap_or_default() != chosen {
            continue;
        }
        found.extend(match_entry(&entry, document, frames, provider));
        if let Some(observed) = parse_iso_date(entry.get("observed_on")) {
            let days = days_from_civil(when.0, when.1, when.2) - days_from_civil(observed.0, observed.1, observed.2);
            if days as i64 > age {
                let ident = entry.get("id").map(py_str).unwrap_or_default();
                let observed_text = entry.get("observed_on").map(py_str).unwrap_or_default();
                stale.push(warning_row(
                    "DRIFT_ENTRY_STALE",
                    None,
                    &format!("drift entry {ident} observed_on {observed_text} is older than {age} days"),
                    "re-check the entry against a current generation or retire it",
                    None,
                ));
            }
        }
    }
    found.extend(stale);
    Ok(Value::List(found))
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
        "join_mitigations" => Ok(Value::Str(join_mitigations(
            &text_items(payload.get("items")),
            &text_items(payload.get("failed")),
        ))),
        "load_registry" => load_registry(payload.get("path").and_then(|v| v.as_str())),
        "registry_warnings" => {
            let document = payload.get("document").cloned().unwrap_or(Value::Map(vec![]));
            let frames = match payload.get("frames") {
                Some(Value::List(items)) => items.clone(),
                _ => match document.get("frames") {
                    Some(Value::List(items)) => items.clone(),
                    _ => vec![],
                },
            };
            registry_warnings(
                &document,
                &frames,
                &payload.get_str("provider"),
                payload.get("as_of"),
                payload.get("max_age_days"),
                payload.get("model").and_then(|v| v.as_str()),
                payload.get("path").and_then(|v| v.as_str()),
            )
        }
        _ => Ok(Value::Null),
    };
    match result {
        Ok(value) => println!("{}", dumps_indent2(&value)),
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}
