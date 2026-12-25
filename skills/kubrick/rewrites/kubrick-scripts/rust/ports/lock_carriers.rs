include!("../common.rs");

fn sibling(name: &str) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(name);
            if candidate.is_file() { return candidate; }
        }
    }
    PathBuf::from("/tmp/kubrick-rewrite-bin").join(name)
}

fn call_port(name: &str, call: &str, payload: &Value) -> Value {
    let output = std::process::Command::new(sibling(name))
        .args(["--call", call, "--json", &dumps_sorted_compact(payload)])
        .output()
        .unwrap_or_else(|_| { eprintln!("lock_carriers could not run {name}"); std::process::exit(1); });
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        let _ = io::stdout().write_all(&output.stdout);
        std::process::exit(output.status.code().unwrap_or(1));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let trimmed = text.trim();
    if trimmed == "true" { return Value::Bool(true); }
    if trimmed == "false" { return Value::Bool(false); }
    parse_json(trimmed).unwrap_or(Value::Null)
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

fn chain_source(frame: &Value) -> Option<String> {
    let raw = frame_field(frame, "join")?;
    match raw.get("chain_from") {
        Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn folded(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn join_is_cut(frame: &Value) -> bool {
    let Some(raw) = frame_field(frame, "join") else { return false };
    if matches!(raw, Value::Str(s) if s == "cut") { return true; }
    if raw.as_map().is_none() { return false; }
    let kind = match raw.get("type") {
        Some(Value::Null) | None => raw.get("join"),
        other => other,
    };
    matches!(kind, Some(Value::Str(s)) if s == "cut")
}

fn inherited_start(frame: &Value) -> bool {
    let Some(raw) = frame_field(frame, "start_frame") else { return false };
    if raw.as_map().is_none() { return false; }
    if matches!(raw.get("inherited"), Some(Value::Bool(true))) { return true; }
    matches!(raw.get("source_shot"), Some(Value::Str(s)) if !s.trim().is_empty())
}

fn start_carries(frame: &Value) -> bool {
    if chain_source(frame).is_some() { return true; }
    if join_is_cut(frame) && inherited_start(frame) { return false; }
    frame_field(frame, "start_frame").map(|v| v.as_map().is_some()).unwrap_or(false)
}

fn explicit_status(frame: &Value, lock_id: &str) -> Option<String> {
    let Some(Value::List(items)) = frame_field(frame, "board_evidence") else { return None };
    for item in items {
        if item.as_map().is_none() || item.get("lock_id").map(py_str).unwrap_or_default() != lock_id { continue; }
        if let Some(status) = item.get("status").and_then(|v| v.as_str()) {
            if ["verified", "contradicted", "unverified"].contains(&status) {
                return Some(status.to_string());
            }
        }
    }
    None
}

fn hands_status(frame: &Value, text: &str, lock: Option<&Value>) -> Option<String> {
    let measured = frame_field(frame, "board_measurements").and_then(|m| m.get("hands")).and_then(|v| v.as_str())?;
    let mut parts = vec![text.to_string()];
    if let Some(lock) = lock {
        for key in ["id", "text", "positive", "negative"] {
            if let Some(Value::Str(value)) = lock.get(key) { parts.push(value.clone()); }
        }
    }
    let blob = parts.join(" ").to_lowercase();
    if !blob.contains("hand") && !blob.contains("silicon") { return None; }
    if measured.trim() == "human" { return Some("contradicted".into()); }
    if measured.trim() == "silicon" { return Some("verified".into()); }
    None
}

fn image_status(frame: &Value, lock_id: &str, text: &str, lock: Option<&Value>) -> (String, Option<String>, Option<String>, Option<String>) {
    match explicit_status(frame, lock_id).as_deref() {
        Some("verified") => return ("verified".into(), Some("board_evidence".into()), None, None),
        Some("contradicted") => return ("contradicted".into(), Some("board_evidence".into()), Some("BOARD_LOCK_CONTRADICTED".into()), None),
        Some("unverified") => return ("unverified".into(), None, Some("BOARD_LOCK_UNVERIFIED".into()), None),
        _ => {}
    }
    match hands_status(frame, text, lock).as_deref() {
        Some("contradicted") => ("contradicted".into(), Some("hands".into()), Some("BOARD_LOCK_CONTRADICTED".into()), Some("HUMAN_HAND_ON_SILICON_LOCK".into())),
        Some("verified") => ("verified".into(), Some("hands".into()), None, None),
        _ => ("unverified".into(), None, Some("BOARD_LOCK_UNVERIFIED".into()), None),
    }
}

fn carrier_record(lock_id: &str, carrier: &str, evidence: Option<&str>, status: &str, code: Option<&str>, detail: Option<&str>) -> Value {
    let mut record = vec![
        ("lock_id".into(), Value::Str(lock_id.into())),
        ("carrier".into(), Value::Str(carrier.into())),
        ("evidence".into(), evidence.map(|s| Value::Str(s.into())).unwrap_or(Value::Null)),
        ("status".into(), Value::Str(status.into())),
    ];
    if let Some(code) = code { record.push(("code".into(), Value::Str(code.into()))); }
    if let Some(detail) = detail { record.push(("detail".into(), Value::Str(detail.into()))); }
    if status == "contradicted" && lock_id.to_lowercase().contains("hand") {
        record.push(("recommendation".into(), Value::Str("refs-only with a material insert plus an identity ref".into())));
    }
    Value::Map(record)
}

fn features() -> &'static [(&'static str, &'static str, &'static str)] {
    &[
        ("nose", "smooth featureless skin where a nose would be", "the locked character's face has no nose"),
        ("eye", "smooth uninterrupted skin where an eye would be", "the locked character's face has no eye"),
        ("eyes", "smooth uninterrupted skin where eyes would be", "the locked character's face has no eyes"),
        ("mouth", "smooth uninterrupted skin where a mouth would be", "the locked character's face has no mouth"),
        ("ear", "smooth uninterrupted skin where an ear would be", "the locked character's head has no ear"),
        ("ears", "smooth uninterrupted skin where ears would be", "the locked character's head has no ears"),
        ("hair", "a hairless scalp", "the locked character has no hair"),
        ("lip", "smooth skin where a lip would be", "the locked character's face has no lip"),
        ("lips", "smooth skin where lips would be", "the locked character's face has no lips"),
        ("teeth", "a closed featureless mouth line", "the locked character's face has no teeth"),
        ("eyebrow", "smooth skin where an eyebrow would be", "the locked character's face has no eyebrow"),
        ("eyebrows", "smooth skin where eyebrows would be", "the locked character's face has no eyebrows"),
    ]
}

fn stripped_lock(negative: &str) -> (String, bool) {
    let raw = negative.trim();
    let lower = raw.to_lowercase();
    for prefix in ["character-lock:", "identity-lock:", "identity:"] {
        if lower.starts_with(prefix) {
            return (raw[prefix.len()..].trim().to_string(), true);
        }
    }
    (raw.to_string(), false)
}

fn no_rest(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    for prefix in ["no ", "without "] {
        if lower.starts_with(prefix) {
            return Some(text[prefix.len()..].to_string());
        }
    }
    None
}

fn character_lock_feature(negative: &str, from_lock: bool) -> Option<String> {
    let (text, prefixed) = stripped_lock(negative);
    let explicit = from_lock || prefixed;
    let rest = no_rest(&text)?;
    let key = rest.trim().to_lowercase();
    if features().iter().any(|(name, _, _)| *name == key) { return Some(key); }
    let first = key.split(' ').next().unwrap_or("").to_string();
    if features().iter().any(|(name, _, _)| *name == first) { return Some(first); }
    if !explicit || key.is_empty() { return None; }
    Some(key)
}

fn character_lock_positive(negative: &str, from_lock: bool) -> bool {
    let (text, prefixed) = stripped_lock(negative);
    let explicit = from_lock || prefixed;
    if no_rest(&text).is_none() {
        return explicit && !text.is_empty() && !matches!(text.trim().to_lowercase().as_str(), "" | "none" | "not_computable");
    }
    character_lock_feature(negative, from_lock).is_some()
}

fn positive_omitted(lock: Option<&Value>, prompt_text: Option<&str>) -> bool {
    let (Some(lock), Some(prompt)) = (lock, prompt_text) else { return false };
    let Some(Value::Str(positive)) = lock.get("positive") else { return false };
    if positive.trim().is_empty() { return false; }
    !folded(prompt).contains(&folded(positive))
}

fn is_positive(kind: &str, text: &str, lock: Option<&Value>) -> bool {
    if let Some(lock) = lock {
        if let Some(Value::Str(positive)) = lock.get("positive") {
            if !positive.trim().is_empty() { return true; }
        }
    }
    if kind == "wardrobe" || kind == "prop" { return true; }
    if kind == "identity" { return character_lock_positive(text, true); }
    false
}

fn characters_of(document: &Value) -> Vec<(String, Value)> {
    match document.get("characters") {
        Some(Value::Map(items)) => items.iter().filter(|(_, v)| v.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn refs_of(spec: &Value) -> Vec<Value> {
    match spec.get("references") {
        Some(Value::List(items)) => items.iter().filter(|i| i.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn reference_attached(frame: &Value, refer: &Value, owner: &str) -> bool {
    matches!(call_port("reference_lint", "reference_attached", &Value::Map(vec![
        ("frame".into(), frame.clone()),
        ("ref".into(), refer.clone()),
        ("owner".into(), Value::Str(owner.into())),
    ])), Value::Bool(true))
}

fn declares_feature(declares: &[String], feature: &str) -> bool {
    matches!(call_port("reference_lint", "declares_feature", &Value::Map(vec![
        ("declares".into(), Value::List(declares.iter().cloned().map(Value::Str).collect())),
        ("feature".into(), Value::Str(feature.into())),
    ])), Value::Bool(true))
}

fn scoped_identity(document: &Value, frame: &Value, character: &str, text: &str) -> bool {
    let feature = character_lock_feature(text, true);
    let spec = characters_of(document).into_iter().find(|(name, _)| name == character).map(|(_, spec)| spec).unwrap_or(Value::Map(vec![]));
    for refer in refs_of(&spec) {
        let applies = match refer.get("applies_to") {
            Some(Value::List(items)) => items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>(),
            _ => continue,
        };
        if applies != [character.to_string()] || !reference_attached(frame, &refer, character) { continue; }
        let declared = match refer.get("declares") {
            Some(Value::List(items)) => items.iter().map(py_str).collect::<Vec<_>>(),
            _ => vec![],
        };
        if let Some(feature) = &feature {
            if declares_feature(&declared, feature) { continue; }
        }
        return true;
    }
    false
}

fn all_refs(document: &Value) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    for (owner, spec) in characters_of(document) {
        for refer in refs_of(&spec) { found.push((owner.clone(), refer)); }
    }
    if let Some(location) = document.get("location") {
        if let Some(Value::List(items)) = location.get("references") {
            for refer in items {
                if refer.as_map().is_some() { found.push((String::new(), refer.clone())); }
            }
        }
    }
    found
}

fn declare_match(document: &Value, frame: &Value, targets: &[String]) -> bool {
    if targets.is_empty() { return false; }
    for (owner, refer) in all_refs(document) {
        if !reference_attached(frame, &refer, &owner) { continue; }
        let Some(Value::List(declares)) = refer.get("declares") else { continue };
        for item in declares {
            if targets.iter().any(|t| t == &folded(&py_str(item))) { return true; }
        }
    }
    false
}

fn positive_targets(lock: Option<&Value>, text: &str) -> Vec<String> {
    let mut targets = vec![folded(text)];
    if let Some(lock) = lock {
        for key in ["id", "positive"] {
            if let Some(Value::Str(value)) = lock.get(key) {
                if !value.trim().is_empty() {
                    let item = folded(value);
                    if !targets.iter().any(|t| t == &item) { targets.push(item); }
                }
            }
        }
    }
    targets
}

fn reference_carries(document: &Value, frame: &Value, kind: &str, text: &str, character: Option<&str>, lock: Option<&Value>) -> bool {
    if (kind == "identity" || kind == "wardrobe") && character.map(|c| !c.is_empty()).unwrap_or(false) {
        return scoped_identity(document, frame, character.unwrap(), text);
    }
    if kind == "light" || kind == "prop" {
        return declare_match(document, frame, &positive_targets(lock, text));
    }
    false
}

fn receipt_matches(document: &Value, frame: &Value, lock_id: &str, character: Option<&str>) -> bool {
    let mut payload = vec![
        ("document".into(), document.clone()),
        ("frame".into(), frame.clone()),
        ("lock_id".into(), Value::Str(lock_id.into())),
    ];
    if let Some(character) = character {
        payload.push(("character".into(), Value::Str(character.into())));
    }
    matches!(call_port("board_qc", "receipt", &Value::Map(payload)), Value::Bool(true))
}

fn carrier_for(document: &Value, frame: &Value, kind: &str, text: &str, character: Option<&str>, lock: Option<&Value>, prompt_text: Option<&str>) -> Value {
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
    if positive_omitted(lock, prompt_text) {
        return carrier_record(&lock_id, "unverified", None, "unverified", Some("LOCK_POSITIVE_NOT_IN_PROMPT"), None);
    }
    if is_positive(kind, text, lock) {
        return carrier_record(&lock_id, "prompt_positive", Some("prompt"), "verified", None, None);
    }
    carrier_record(&lock_id, "prompt_negative_only", None, "unverified", None, None)
}

fn row(shot: &str, lock: &str, kind: &str, carrier: &str, critical: bool, code: Option<&str>) -> Value {
    let mut item = vec![
        ("shot".into(), Value::Str(shot.into())),
        ("lock".into(), Value::Str(lock.into())),
        ("kind".into(), Value::Str(kind.into())),
        ("carrier".into(), Value::Str(carrier.into())),
    ];
    if critical { item.push(("critical".into(), Value::Bool(true))); }
    if let Some(code) = code { item.push(("code".into(), Value::Str(code.into()))); }
    Value::Map(item)
}

fn recorded(shot: &str, lock: &str, kind: &str, record: &Value, critical: bool) -> Value {
    let code = if record.get("code").and_then(|v| v.as_str()) == Some("LOCK_POSITIVE_NOT_IN_PROMPT") {
        Some("LOCK_POSITIVE_NOT_IN_PROMPT")
    } else { None };
    row(shot, lock, kind, record.get("carrier").and_then(|v| v.as_str()).unwrap_or(""), critical, code)
}

fn lock_character(document: &Value, text: &str) -> Option<String> {
    let folded_text = folded(text);
    for (name, spec) in characters_of(document) {
        let Some(Value::List(items)) = spec.get("character_locks") else { continue };
        for item in items {
            if folded(&py_str(item)) == folded_text { return Some(name); }
        }
    }
    None
}

fn wardrobe_character(line: &str) -> Option<String> {
    let marker = "WARDROBE LOCK: ";
    let rest = line.strip_prefix(marker)?;
    let name = rest.split(" wears ").next().unwrap_or("").trim();
    if name.is_empty() { None } else { Some(name.to_string()) }
}

fn prop_id(line: &str) -> Option<String> {
    let (head, _) = line.split_once(" LOCK:")?;
    Some(head.trim().to_lowercase().replace(' ', "_"))
}

fn screen_mode(frame: &Value) -> (String, Vec<String>) {
    let result = call_port("reference_lint", "screen_mode", &Value::Map(vec![("frame".into(), frame.clone())]));
    let mode = result.as_list().and_then(|i| i.first()).and_then(|v| v.as_str()).unwrap_or("absent").to_string();
    let present = result.as_list().and_then(|i| i.get(1)).and_then(|v| v.as_list()).cloned().unwrap_or_default().into_iter().map(|v| py_str(&v)).collect();
    (mode, present)
}

fn names(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(text)) if !text.trim().is_empty() => vec![text.trim().to_string()],
        Some(Value::List(items)) => items.iter().filter_map(|i| i.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        _ => vec![],
    }
}

fn lock_aspect(lock: &Value) -> String {
    if let Some(Value::Str(aspect)) = lock.get("aspect") {
        let aspect = aspect.trim().to_lowercase();
        if aspect == "appearance" || aspect == "action" { return aspect; }
    }
    if let Some(Value::Str(kind)) = lock.get("kind") {
        let kind = kind.trim().to_lowercase();
        if kind == "identity" || kind == "wardrobe" { return "appearance".into(); }
    }
    "action".into()
}

fn pov_skips(lock: &Value, view: &str) -> bool {
    if view.trim().to_lowercase() != "pov" { return false; }
    match lock.get("character") {
        Some(Value::Str(character)) if !character.trim().is_empty() => lock_aspect(lock) == "appearance",
        _ => false,
    }
}

fn lock_applies(document: &Value, frame: &Value, lock: &Value) -> bool {
    let owner = match lock.get("character") {
        Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    };
    if let Some(owner) = &owner {
        let (mode, present) = screen_mode(frame);
        let applies = (present.is_empty() && mode == "absent") || present.iter().any(|n| n == owner);
        if !applies { return false; }
    }
    let mut labels = Vec::new();
    if let Some(Value::List(frames)) = document.get("frames") {
        if let Some(index) = frames.iter().position(|item| item == frame) {
            labels.push(frame_id(&frames[index], index + 1));
            if let Some(Value::Str(shot)) = frames[index].get("shot_id") {
                if !shot.trim().is_empty() { labels.push(shot.trim().to_string()); }
            } else {
                labels.push(frame_id(&frames[index], index + 1));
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
    let (_, present) = screen_mode(frame);
    let location = call_port("hold_scope", "shot_location", &Value::Map(vec![
        ("document".into(), document.clone()),
        ("frame".into(), frame.clone()),
    ])).as_str().unwrap_or("").to_string();
    let view = call_port("hold_scope", "frame_view", &Value::Map(vec![
        ("frame".into(), frame.clone()),
    ])).as_str().unwrap_or("").to_string();
    let scope = lock.get("scope");
    let locs = names(scope.and_then(|s| s.get("locations")));
    let shots = names(scope.and_then(|s| s.get("shots")));
    let chars = names(scope.and_then(|s| s.get("characters")));
    if !locs.is_empty() && !locs.iter().any(|n| n == &location) { return false; }
    if !shots.is_empty() && !shots.iter().any(|n| labels.iter().any(|l| l == n)) { return false; }
    if !chars.is_empty() && !chars.iter().any(|n| present.iter().any(|c| c == n)) { return false; }
    if pov_skips(lock, &view) { return false; }
    let views = names(lock.get("views"));
    if !views.is_empty() && !views.iter().any(|n| n == &view) { return false; }
    true
}

fn compiled_prompt_text(document: &Value) -> Vec<(String, String)> {
    match document.get("locks") {
        Some(Value::List(_)) | Some(Value::Str(_)) => {}
        _ => return vec![],
    }
    let shots = call_port("storyboard_prompts", "shots_from_document", &Value::Map(vec![("document".into(), document.clone())]));
    let mut found = Vec::new();
    if let Some(items) = shots.as_list() {
        for shot in items {
            if let Some(Value::Str(prompt)) = shot.get("prompt") {
                found.push((py_str(shot.get("shot_id").unwrap_or(&Value::Null)), prompt.clone()));
            }
        }
    }
    found
}

fn frame_prompt(frame: &Value, shot: &str, prompts: Option<&[(String, String)]>) -> Option<String> {
    if let Some(Value::Str(own)) = frame.get("prompt") {
        if !own.trim().is_empty() { return Some(own.clone()); }
    }
    let prompts = prompts?;
    Some(prompts.iter().find(|(id, _)| id == shot).map(|(_, p)| p.clone()).unwrap_or_default())
}

fn carrier_rows(document: &Value, frames: &[Value], prompts: Option<&[(String, String)]>) -> Vec<Value> {
    let assigned = call_port("continuity_locks", "prop_assignments", &Value::Map(vec![
        ("document".into(), document.clone()),
        ("frames".into(), Value::List(frames.to_vec())),
    ]));
    let lines = assigned.as_list().and_then(|i| i.first()).cloned().unwrap_or(Value::Map(vec![]));
    let mut rows = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, offset + 1);
        let locks = match document.get("character_locks") {
            Some(Value::List(items)) => items.clone(),
            _ => vec![],
        };
        let frame_locks = call_port("reference_lint", "frame_locks", &Value::Map(vec![
            ("document".into(), document.clone()),
            ("frame".into(), frame.clone()),
            ("locks".into(), Value::List(locks)),
        ]));
        if let Some(items) = frame_locks.as_list() {
            for text in items {
                let text = py_str(text);
                let character = lock_character(document, &text);
                let record = carrier_for(document, frame, "identity", &text, character.as_deref(), None, None);
                rows.push(recorded(&shot, &text, "identity", &record, false));
            }
        }
        let wardrobe = call_port("reference_lint", "wardrobe_lines_for", &Value::Map(vec![
            ("document".into(), document.clone()),
            ("frame".into(), frame.clone()),
        ]));
        if let Some(items) = wardrobe.as_list() {
            for line in items {
                let line = py_str(line);
                let character = wardrobe_character(&line);
                let record = carrier_for(document, frame, "wardrobe", &line, character.as_deref(), None, None);
                rows.push(recorded(&shot, &line, "wardrobe", &record, false));
            }
        }
        let prop_lines = lines.get(&shot).and_then(|v| v.as_list()).cloned().unwrap_or_default();
        for line in prop_lines {
            let line = py_str(&line);
            let ident = prop_id(&line).unwrap_or_else(|| line.clone());
            let lock = Value::Map(vec![("id".into(), Value::Str(ident.clone()))]);
            let record = carrier_for(document, frame, "prop", &ident, None, Some(&lock), None);
            rows.push(recorded(&shot, &ident, "prop", &record, false));
        }
        if let Some(Value::List(raw)) = document.get("locks") {
            let prompt = frame_prompt(frame, &shot, prompts);
            for lock in raw {
                if lock.as_map().is_none() { continue; }
                let owner = match lock.get("character") {
                    Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
                    _ => None,
                };
                if !lock_applies(document, frame, lock) { continue; }
                let kind = {
                    let raw_kind = lock.get("kind").map(py_str).unwrap_or_else(|| "light".into());
                    let trimmed = raw_kind.trim();
                    if trimmed.is_empty() { "light".into() } else { trimmed.to_string() }
                };
                let ident = py_str(lock.get("id").or_else(|| lock.get("negative")).unwrap_or(&Value::Str(kind.clone())));
                let text = py_str(lock.get("negative").or_else(|| lock.get("positive")).unwrap_or(&Value::Str(ident.clone())));
                let record = carrier_for(document, frame, &kind, &text, owner.as_deref(), Some(lock), prompt.as_deref());
                rows.push(recorded(&shot, &ident, &kind, &record, matches!(lock.get("critical"), Some(Value::Bool(true)))));
            }
        }
    }
    rows
}

fn recommendation(provider: &str, document: Option<&Value>) -> String {
    let base = "use a start frame or a reference that already shows the locked state, and add the positive restatement";
    let mut payload = vec![("provider".into(), Value::Str(provider.into()))];
    if let Some(document) = document { payload.push(("document".into(), document.clone())); }
    let caps = call_port("provider_capabilities", "capabilities_for_document", &Value::Map(payload));
    if matches!(caps.get("negative_prompt_effective"), Some(Value::Bool(true))) {
        base.into()
    } else {
        format!("{base}; {provider} negative_prompt_effective is false")
    }
}

fn negative_only_warnings(document: &Value, frames: &[Value], provider: &str) -> Vec<Value> {
    let mut found = Vec::new();
    for row in carrier_rows(document, frames, None) {
        if row.get("carrier").and_then(|v| v.as_str()) != Some("prompt_negative_only") { continue; }
        if !matches!(row.get("critical"), Some(Value::Bool(true))) { continue; }
        let shot = row.get("shot").map(py_str).unwrap_or_default();
        let ident = row.get("lock").map(py_str).unwrap_or_default();
        found.push(Value::Map(vec![
            ("code".into(), Value::Str("NEGATIVE_ONLY_LOCK".into())),
            ("shot".into(), if shot.is_empty() { Value::Null } else { Value::Str(shot.clone()) }),
            ("message".into(), Value::Str(format!("lock {ident} on {shot} is carried only by a negative prompt"))),
            ("recommendation".into(), Value::Str(recommendation(provider, Some(document)))),
        ]));
    }
    found
}

fn lock_table(document: &Value, frames: &[Value]) -> Vec<Value> {
    let prompts = compiled_prompt_text(document);
    carrier_rows(document, frames, Some(&prompts))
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
        _ => document.get("frames").and_then(|v| v.as_list()).cloned().unwrap_or_default(),
    };
    let frame = payload.get("frame").cloned().unwrap_or(Value::Map(vec![]));
    let result = match call.as_str() {
        "lock_table" => Value::List(lock_table(&document, &frames)),
        "carrier_rows" => {
            let prompts = payload.get("prompts").and_then(|v| v.as_map()).map(|items| items.iter().map(|(k, v)| (k.clone(), py_str(v))).collect::<Vec<_>>());
            Value::List(carrier_rows(&document, &frames, prompts.as_deref()))
        }
        "carrier_for" => carrier_for(
            &document,
            &frame,
            payload.get("kind").and_then(|v| v.as_str()).unwrap_or("lock"),
            payload.get("text").and_then(|v| v.as_str()).unwrap_or(""),
            payload.get("character").and_then(|v| v.as_str()),
            payload.get("lock"),
            payload.get("prompt_text").and_then(|v| v.as_str()),
        ),
        "negative_only_warnings" => Value::List(negative_only_warnings(&document, &frames, payload.get("provider").and_then(|v| v.as_str()).unwrap_or("generic"))),
        "positive_omitted" => Value::Bool(positive_omitted(payload.get("lock"), payload.get("prompt_text").and_then(|v| v.as_str()))),
        "compiled_prompt_text" => Value::Map(compiled_prompt_text(&document).into_iter().map(|(k, v)| (k, Value::Str(v))).collect()),
        "recommendation" => Value::Str(recommendation(payload.get("provider").and_then(|v| v.as_str()).unwrap_or("generic"), payload.get("document"))),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
