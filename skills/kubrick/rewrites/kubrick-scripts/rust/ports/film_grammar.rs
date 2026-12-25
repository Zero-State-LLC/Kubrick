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

fn require_module(module: &str, package: &str) {
    if module_present(module) {
        return;
    }
    let message = format!("{package} is required; install it with `python3 -m pip install -r requirements.txt`");
    if matches!(env::var("KUBRICK_DIAGNOSTICS").ok().as_deref(), Some("json" | "1" | "true" | "JSON" | "True" | "TRUE")) {
        eprintln!(
            "{{\"code\":\"DEPENDENCY_MISSING\",\"context\":{{\"install\":\"python3 -m pip install -r requirements.txt\",\"module\":\"{module}\",\"package\":\"{package}\"}},\"exit_code\":4,\"message\":\"{message}\",\"reason_vector\":[\"DEPENDENCY_MISSING\"],\"recoverable\":true,\"schema_version\":\"1.0.0\",\"status\":\"DEPENDENCY_UNAVAILABLE\"}}"
        );
    } else {
        eprintln!("{message}");
    }
    std::process::exit(4);
}

fn known_frame_keys() -> &'static [&'static str] {
    &[
        "join", "opens_with", "prop_states", "characters", "wardrobe", "apply_techniques", "action",
        "reference_images", "cast", "start_frame", "counts", "shot_id", "screen_side", "axis_change",
        "light_states", "object_states", "keep", "camera", "cut", "framing", "end_framing", "continuity",
        "location_ref", "frame_id", "ordinal", "node_states", "motif_ownership", "material_states",
        "residue", "residue_add", "convergence_sites", "required_mutations", "prohibited_resets",
        "allow_resets", "duration_seconds", "durationSeconds", "duration", "title", "scene", "sound",
        "audio_sound", "speech_lines", "dialogue", "lines", "speech", "negative_constraints", "prompt",
        "state_constraints", "continuity_from_previous", "provider_parameters", "qualityPreset",
        "quality_preset", "aspect_ratio", "aspectRatio", "board_measurements", "board_evidence", "ask",
        "video_prompt", "videoPrompt",
    ]
}

fn py_repr_local(v: &Value) -> String {
    py_repr(v)
}

fn warning_row(code: &str, shot: &str, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), Value::Str(shot.into())),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(value) = frame.get(key) {
        if !matches!(value, Value::Null) {
            return Some(value);
        }
    }
    frame.get("provider_parameters").and_then(|params| params.get(key)).filter(|v| !matches!(v, Value::Null))
}

fn frame_id(frame: &Value, index: usize) -> String {
    match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => format!("frame-{index:03}"),
    }
}

fn norm(text: &str) -> String {
    let mut cleaned = String::new();
    for ch in text.chars() {
        if ch == '\'' || ch == '\u{2019}' {
            continue;
        }
        if ch == '_' || ch == '-' {
            cleaned.push(' ');
        } else {
            cleaned.extend(ch.to_lowercase());
        }
    }
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn negated(norm: &str) -> bool {
    let chars: Vec<char> = norm.chars().collect();
    let words = ["no", "not", "non", "never", "without", "avoid", "dont"];
    let mut i = 0;
    while i < chars.len() {
        if i > 0 && is_word(chars[i - 1]) {
            i += 1;
            continue;
        }
        for word in words {
            let w: Vec<char> = word.chars().collect();
            if i + w.len() <= chars.len() && chars[i..i + w.len()] == w[..] {
                let end = i + w.len();
                if end == chars.len() || !is_word(chars[end]) {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn split_parts(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i < chars.len() {
        let sep = chars[i] == ',' || chars[i] == ';' || chars[i] == '+';
        let and = i + 3 <= chars.len()
            && chars[i].eq_ignore_ascii_case(&'a')
            && chars[i + 1].eq_ignore_ascii_case(&'n')
            && chars[i + 2].eq_ignore_ascii_case(&'d')
            && (i == 0 || chars[i - 1].is_whitespace())
            && (i + 3 == chars.len() || chars[i + 3].is_whitespace());
        if sep || and {
            let piece = current.trim().to_string();
            if !piece.is_empty() {
                parts.push(piece);
            }
            current.clear();
            i += if and { 3 } else { 1 };
            continue;
        }
        current.push(chars[i]);
        i += 1;
    }
    let piece = current.trim().to_string();
    if !piece.is_empty() {
        parts.push(piece);
    }
    parts
}

fn parts_of(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Str(text) => {
            let text = text.trim();
            if text.is_empty() { Some(vec![]) } else { Some(split_parts(text)) }
        }
        Value::List(items) => {
            let mut parts = Vec::new();
            for item in items {
                let Value::Str(text) = item else { return None };
                if !text.trim().is_empty() {
                    parts.push(text.trim().to_string());
                }
            }
            Some(parts)
        }
        _ => None,
    }
}

fn lens_number(value: &Value) -> Option<f64> {
    let parsed = match value {
        Value::Bool(_) => return None,
        Value::Int(n) => *n as f64,
        Value::Float(n) => *n,
        Value::Str(s) => s.parse().ok()?,
        _ => return None,
    };
    if parsed <= 0.0 { None } else { Some(parsed) }
}

struct Library {
    entries: Vec<Value>,
    index: Vec<((String, String), usize)>,
}

fn load_grammar(path: Option<&str>) -> Result<Library, String> {
    require_module("yaml", "PyYAML");
    require_module("jsonschema", "jsonschema");
    let root = skill_root();
    let target = path.map(PathBuf::from).unwrap_or_else(|| root.join("assets/grammar/film_grammar.yaml"));
    let text = match fs::read_to_string(&target) {
        Ok(text) => text,
        Err(_) => return Err(format!("[Errno 2] No such file or directory: '{}'", target.display())),
    };
    let loaded = parse_yaml(&text).map_err(|e| e.to_string())?;
    if loaded.as_map().is_none() {
        return Err("film grammar must be an object".into());
    }
    let schema_path = root.join("schemas/film-grammar.schema.json");
    let schema = parse_json(&fs::read_to_string(&schema_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let errors = iter_errors(&loaded, &schema, &schema_path);
    if let Some(first) = errors.first() {
        return Err(format!("film grammar schema invalid: {}", first.message));
    }
    let Some(Value::List(raw)) = loaded.get("entries") else {
        return Err("film grammar entries must be a list".into());
    };
    let mut entries = Vec::new();
    for item in raw {
        if item.as_map().is_none() {
            return Err("film grammar entry must be an object".into());
        }
        entries.push(item.clone());
    }
    let mut seen = Vec::new();
    for entry in &entries {
        let Some(Value::Str(ident)) = entry.get("id") else {
            return Err("film grammar entry is missing an id".into());
        };
        if ident.trim().is_empty() {
            return Err("film grammar entry is missing an id".into());
        }
        let key = ident.trim().to_string();
        if seen.iter().any(|s| s == &key) {
            return Err(format!("duplicate film grammar id {key}"));
        }
        seen.push(key);
    }
    let mut index: Vec<((String, String), usize)> = Vec::new();
    for (idx, entry) in entries.iter().enumerate() {
        let category = entry.get("category").map(py_str).unwrap_or_default();
        let ident = entry.get("id").map(py_str).unwrap_or_default();
        let mut names = vec![ident.clone()];
        if let Some(Value::List(aliases)) = entry.get("aliases") {
            names.extend(aliases.iter().map(py_str));
        }
        for name in names {
            if name.trim().is_empty() {
                continue;
            }
            let key = (category.clone(), norm(&name));
            if let Some((_, prior)) = index.iter().find(|(k, _)| k == &key) {
                let prior_id = entries[*prior].get("id").map(py_str).unwrap_or_default();
                if prior_id != ident {
                    return Err(format!("film grammar alias {} is used by {prior_id} and {ident}", py_repr_local(&Value::Str(name.clone()))));
                }
            }
            if let Some(slot) = index.iter_mut().find(|(k, _)| k == &key) {
                slot.1 = idx;
            } else {
                index.push((key, idx));
            }
        }
    }
    let mut ranges = Vec::new();
    for entry in &entries {
        if entry.get("category").and_then(|v| v.as_str()) != Some("lens_band") {
            continue;
        }
        if let Some((low, high)) = band_bounds(entry)? {
            ranges.push((low, high, entry.get("id").map(py_str).unwrap_or_default()));
        }
    }
    ranges.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.partial_cmp(&b.1).unwrap()));
    for pair in ranges.windows(2) {
        if pair[1].0 <= pair[0].1 {
            return Err(format!("lens bands {} and {} overlap", pair[0].2, pair[1].2));
        }
    }
    Ok(Library { entries, index })
}

fn band_bounds(entry: &Value) -> Result<Option<(f64, f64)>, String> {
    let low = match entry.get("lens_mm_min") {
        Some(Value::Bool(_)) | None | Some(Value::Null) => return Ok(None),
        Some(Value::Int(n)) => *n as f64,
        Some(Value::Float(n)) => *n,
        _ => return Ok(None),
    };
    match entry.get("lens_mm_max") {
        None | Some(Value::Null) => Ok(Some((low, f64::INFINITY))),
        Some(Value::Bool(_)) => Err(format!("lens band {} has a non-numeric lens_mm_max", entry.get("id").map(py_str).unwrap_or_default())),
        Some(Value::Int(n)) => {
            let upper = *n as f64;
            if upper < low {
                return Err(format!("lens band {} ends before it starts", entry.get("id").map(py_str).unwrap_or_default()));
            }
            Ok(Some((low, upper)))
        }
        Some(Value::Float(n)) => {
            if *n < low {
                return Err(format!("lens band {} ends before it starts", entry.get("id").map(py_str).unwrap_or_default()));
            }
            Ok(Some((low, *n)))
        }
        _ => Err(format!("lens band {} has a non-numeric lens_mm_max", entry.get("id").map(py_str).unwrap_or_default())),
    }
}

fn match_term(text: &str, category: &str, library: &Library, field: &str) -> Option<usize> {
    let normed = norm(text);
    if negated(&normed) {
        return None;
    }
    let part = if field == "focus" { "focus" } else { "" };
    if let Some((_, idx)) = library.index.iter().find(|((cat, alias), _)| cat == category && alias == &normed) {
        let ident = library.entries[*idx].get("id").map(py_str).unwrap_or_default();
        if ident.contains(part) {
            return Some(*idx);
        }
    }
    let mut best = None;
    let mut best_len = 0;
    let padded = format!(" {normed} ");
    for ((cat, alias), idx) in &library.index {
        if cat != category || alias.is_empty() || alias.len() <= best_len {
            continue;
        }
        let ident = library.entries[*idx].get("id").map(py_str).unwrap_or_default();
        if !ident.contains(part) {
            continue;
        }
        if padded.contains(&format!(" {alias} ")) {
            best = Some(*idx);
            best_len = alias.len();
        }
    }
    best
}

fn term_warning(shot: &str, field: &str, value: &Value) -> Value {
    let negated_word = if negated(&norm(&py_str(value))) { "negated " } else { "" };
    warning_row(
        "UNKNOWN_GRAMMAR_TERM",
        shot,
        &format!("unknown {negated_word}{field} term {}", py_repr_local(&Value::Str(py_str(value).trim().to_string()))),
        "use an id from assets/grammar/film_grammar.yaml; omit a move instead of negating it",
    )
}

fn phrases_for(value: &Value, category: &str, library: &Library, shot: &str, field: &str) -> (Vec<String>, Vec<usize>, Vec<Value>) {
    let Some(parts) = parts_of(value) else {
        return (vec![], vec![], vec![term_warning(shot, field, value)]);
    };
    let mut phrases = Vec::new();
    let mut matched = Vec::new();
    let mut warns = Vec::new();
    for part in parts {
        let Some(idx) = match_term(&part, category, library, field) else {
            warns.push(term_warning(shot, field, &Value::Str(part)));
            continue;
        };
        let phrase = library.entries[idx].get("prompt_phrase").map(py_str).unwrap_or_default().trim().to_string();
        if !phrase.is_empty() && !phrases.iter().any(|p| p == &phrase) {
            phrases.push(phrase);
        }
        matched.push(idx);
    }
    (phrases, matched, warns)
}

fn band_for(millimetres: f64, library: &Library) -> Option<usize> {
    let mut found = Vec::new();
    for (idx, entry) in library.entries.iter().enumerate() {
        if entry.get("category").and_then(|v| v.as_str()) != Some("lens_band") {
            continue;
        }
        if let Ok(Some((low, high))) = band_bounds(entry) {
            if low <= millimetres && millimetres <= high {
                found.push(idx);
            }
        }
    }
    if found.len() == 1 { Some(found[0]) } else { None }
}

fn shown_mm(millimetres: f64) -> String {
    if millimetres.fract() == 0.0 {
        format!("{}", millimetres as i64)
    } else {
        format_float(millimetres)
    }
}

fn lens_clauses(value: &Value, library: &Library, shot: &str) -> (Vec<String>, Vec<Value>) {
    let Some(millimetres) = lens_number(value) else {
        return (vec![], vec![warning_row(
            "UNKNOWN_GRAMMAR_TERM",
            shot,
            &format!("lens_mm {} is not a focal length", py_repr_local(value)),
            "set lens_mm to a number of millimetres",
        )]);
    };
    let shown = shown_mm(millimetres);
    let mut phrases = vec![format!("{shown} mm lens")];
    let Some(idx) = band_for(millimetres, library) else {
        return (phrases, vec![warning_row(
            "LENS_BAND_UNMAPPED",
            shot,
            &format!("lens {shown} mm does not fall in a known lens band"),
            "choose a focal length inside a declared lens band",
        )]);
    };
    let phrase = library.entries[idx].get("prompt_phrase").map(py_str).unwrap_or_default().trim().to_string();
    if !phrase.is_empty() {
        phrases.push(phrase);
    }
    (phrases, vec![])
}

fn chains(frame: &Value) -> bool {
    match frame_field(frame, "join") {
        Some(join) if join.as_map().is_some() => {
            matches!(join.get("chain_from"), Some(Value::Str(s)) if !s.trim().is_empty())
        }
        _ => false,
    }
}

fn chain_warning(frame: &Value, entries: &[usize], library: &Library, shot: &str) -> Option<Value> {
    let primary: Vec<usize> = entries.iter().copied().filter(|idx| {
        let ident = library.entries[*idx].get("id").map(py_str).unwrap_or_default();
        ident != "handheld" && ident != "stabilised-float"
    }).collect();
    if primary.len() > 1 {
        let listed = primary.iter().map(|idx| library.entries[*idx].get("id").map(py_str).unwrap_or_else(|| "move".into())).collect::<Vec<_>>().join(", ");
        return Some(warning_row(
            "MOVE_CHAIN_CONFLICT",
            shot,
            &format!("{listed} on {shot} names more than one primary camera move"),
            "keep one camera move",
        ));
    }
    if !chains(frame) {
        return None;
    }
    let mut names = Vec::new();
    for idx in entries {
        let entry = &library.entries[*idx];
        let Some(Value::List(conflicts)) = entry.get("conflicts") else { continue };
        if !conflicts.iter().any(|c| py_str(c) == "chain_from_start_frame") {
            continue;
        }
        let ident = entry.get("id").map(py_str).unwrap_or_else(|| "move".into());
        if !names.iter().any(|n| n == &ident) {
            names.push(ident);
        }
    }
    if names.is_empty() {
        return None;
    }
    Some(warning_row(
        "MOVE_CHAIN_CONFLICT",
        shot,
        &format!("{} on {shot} chains from a start frame; a snap or whip cannot ride that chain", names.join(", ")),
        "cut to the new angle, or remove the snap or whip move",
    ))
}

struct Resolved {
    framing: Vec<String>,
    movement: Vec<String>,
    cuts: Vec<String>,
    warnings: Vec<Value>,
}

fn resolve(frame: &Value, shot: &str, library: &Library) -> Resolved {
    let mut framing = Vec::new();
    let mut movement = Vec::new();
    let mut cuts = Vec::new();
    let mut warns = Vec::new();
    if let Some(camera) = frame_field(frame, "camera") {
        if let Some(map) = camera.as_map() {
            let mut move_entries = Vec::new();
            for (field, category, bucket) in [
                ("size", "shot_size", "framing"),
                ("angle", "angle", "framing"),
                ("move", "move", "movement"),
                ("focus", "move", "movement"),
            ] {
                let Some((_, value)) = map.iter().find(|(k, _)| k == field) else { continue };
                if matches!(value, Value::Null) { continue; }
                let (phrases, matched, field_warns) = phrases_for(value, category, library, shot, field);
                warns.extend(field_warns);
                if bucket == "framing" { framing.extend(phrases); } else { movement.extend(phrases); }
                if field == "move" { move_entries = matched; }
            }
            if let Some((_, lens)) = map.iter().find(|(k, _)| k == "lens_mm") {
                if !matches!(lens, Value::Null) {
                    let (lens_phrases, lens_warns) = lens_clauses(lens, library, shot);
                    framing.extend(lens_phrases);
                    warns.extend(lens_warns);
                }
            }
            if let Some(chain) = chain_warning(frame, &move_entries, library, shot) {
                warns.push(chain);
            }
        }
    }
    if let Some(cut) = frame_field(frame, "cut") {
        let (phrases, _, field_warns) = phrases_for(cut, "edit", library, shot, "cut");
        cuts.extend(phrases);
        warns.extend(field_warns);
    }
    Resolved { framing, movement, cuts, warnings: warns }
}

fn mappings(frames: &Value) -> Vec<Value> {
    match frames {
        Value::List(items) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn unknown_rows(frame: &Value, shot: &str) -> Vec<Value> {
    let mut found = Vec::new();
    if let Some(map) = frame.as_map() {
        for (key, _) in map {
            if !known_frame_keys().contains(&key.as_str()) {
                found.push(warning_row(
                    "UNKNOWN_FIELD",
                    shot,
                    &format!("unknown frame field {} was not copied", py_repr_local(&Value::Str(key.clone()))),
                    "remove the field or add it to the storyboard frame schema",
                ));
            }
        }
    }
    let Some(camera) = frame_field(frame, "camera") else { return found };
    let Some(map) = camera.as_map() else {
        found.push(warning_row(
            "UNKNOWN_FIELD",
            shot,
            "camera must be an object",
            "set camera to size, angle, lens_mm, move, and focus",
        ));
        return found;
    };
    for (key, _) in map {
        if !["size", "angle", "lens_mm", "move", "focus"].contains(&key.as_str()) {
            found.push(warning_row(
                "UNKNOWN_FIELD",
                shot,
                &format!("unknown camera field {} was not copied", py_repr_local(&Value::Str(key.clone()))),
                "use size, angle, lens_mm, move, or focus",
            ));
        }
    }
    found
}

fn frame_prep_warnings(frames: &Value, library: &Library) -> Vec<Value> {
    let mut found = Vec::new();
    let mut directed = Vec::new();
    for (offset, frame) in mappings(frames).into_iter().enumerate() {
        let shot = frame_id(&frame, offset + 1);
        found.extend(unknown_rows(&frame, &shot));
        if frame_field(&frame, "camera").is_some() || frame_field(&frame, "cut").is_some() {
            directed.push((shot, frame));
        }
    }
    for (shot, frame) in directed {
        found.extend(resolve(&frame, &shot, library).warnings);
    }
    found
}

fn direction_clauses(frame: &Value, library: &Library) -> Vec<String> {
    if frame_field(frame, "camera").is_none() && frame_field(frame, "cut").is_none() {
        return vec![];
    }
    let shot = match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => "frame".into(),
    };
    let resolved = resolve(frame, &shot, library);
    let mut out = resolved.framing;
    out.extend(resolved.movement);
    out.extend(resolved.cuts);
    out
}

fn shot_camera(frame: &Value, library: &Library) -> Value {
    if frame_field(frame, "camera").is_none() {
        return Value::Map(vec![
            ("framing".into(), Value::Str("evidenced framing".into())),
            ("movement".into(), Value::Str("static unless evidenced".into())),
        ]);
    }
    let shot = match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => "frame".into(),
    };
    let resolved = resolve(frame, &shot, library);
    let framing = if resolved.framing.is_empty() { "evidenced framing".into() } else { resolved.framing.join("; ") };
    let movement = if resolved.movement.is_empty() { "static unless evidenced".into() } else { resolved.movement.join("; ") };
    Value::Map(vec![
        ("framing".into(), Value::Str(framing)),
        ("movement".into(), Value::Str(movement)),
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
    let library = match load_grammar(payload.get("path").and_then(|v| v.as_str())) {
        Ok(lib) => lib,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };
    let empty = Value::Map(vec![]);
    let frame = payload.get("frame").cloned().unwrap_or(empty);
    let frames = payload.get("frames").cloned().unwrap_or(Value::List(vec![]));
    let result = match call.as_str() {
        "load_grammar" => Value::Int(library.entries.len() as i64),
        "frame_prep_warnings" => Value::List(frame_prep_warnings(&frames, &library)),
        "storyboard_warning_lines" => Value::List(frame_prep_warnings(&frames, &library).into_iter().map(|item| {
            Value::Str(format!("{}: {}", item.get("code").map(py_str).unwrap_or_else(|| "WARNING".into()), item.get("message").map(py_str).unwrap_or_default()))
        }).collect()),
        "direction_clauses" => Value::List(direction_clauses(&frame, &library).into_iter().map(Value::Str).collect()),
        "shot_camera" => shot_camera(&frame, &library),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
