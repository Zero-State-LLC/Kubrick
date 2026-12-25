include!("../common.rs");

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
    let raw = as_text(frame.get("frame_id"));
    if raw.is_empty() { format!("frame-{index:03}") } else { raw }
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

fn rows(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(v @ Value::Map(_)) => vec![v.clone()],
        Some(Value::List(items)) => items.iter().filter(|v| v.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn pack_of(spec: &Value) -> Option<Value> {
    as_mapping(spec.get("ref_pack")).cloned()
}

fn pack_hashes(document: &Value) -> Value {
    let mut found = Vec::new();
    for (name, spec) in characters_of(document) {
        let Some(pack) = pack_of(&spec) else { continue };
        let digest = as_text(pack.get("asset_hash"));
        if !digest.is_empty() {
            found.push((name, Value::Str(digest)));
        }
    }
    Value::Map(found)
}

fn on_screen(frame: &Value, names: &[String]) -> Vec<String> {
    let (mode, present) = screen_mode(frame);
    if mode == "absent" {
        return names.to_vec();
    }
    names.iter().filter(|n| present.iter().any(|p| p == *n)).cloned().collect()
}

fn chained(frame: &Value) -> bool {
    matches!(frame.get("join"), Some(Value::Map(_))) && !as_text(frame.get("join").and_then(|j| j.get("chain_from"))).is_empty()
}

fn start_used(frame: &Value) -> bool {
    if chained(frame) {
        return true;
    }
    let Some(start) = as_mapping(frame.get("start_frame")) else { return false };
    ["asset", "sourceFrame", "source_shot"].iter().any(|key| !as_text(start.get(key)).is_empty())
}

fn shot_mode(frame: &Value, document: &Value) -> String {
    for source in [frame, document] {
        let raw = {
            let a = as_text(source.get("input_mode"));
            if a.is_empty() { as_text(source.get("resolver")) } else { a }
        };
        if matches!(raw.as_str(), "start_frame" | "refs_only" | "first_last") {
            return raw;
        }
    }
    if start_used(frame) && as_mapping(frame.get("end_framing")).is_some() {
        return "first_last".into();
    }
    if start_used(frame) {
        return "start_frame".into();
    }
    "refs_only".into()
}

fn size_of(frame: &Value) -> String {
    let framing = as_mapping(frame.get("framing")).cloned().unwrap_or(Value::Map(vec![]));
    let camera = as_mapping(frame.get("camera")).cloned().unwrap_or(Value::Map(vec![]));
    let size = as_text(framing.get("size"));
    if size.is_empty() { as_text(camera.get("size")) } else { size }
}

fn new_angle(frame: &Value, previous: Option<&Value>) -> bool {
    if matches!(frame.get("new_angle"), Some(Value::Bool(true))) {
        return true;
    }
    let mut parts = Vec::new();
    match frame.get("cut") {
        Some(Value::Str(s)) => parts.push(s.clone()),
        Some(Value::List(items)) => {
            for item in items {
                if let Some(s) = item.as_str() {
                    parts.push(s.to_string());
                }
            }
        }
        _ => {}
    }
    let blob = parts.join(" ").to_lowercase().replace('_', "-");
    if blob.contains("thirty-degree") || blob.contains("new-angle") {
        return true;
    }
    let Some(previous) = previous else { return false };
    let current = size_of(frame);
    let prior = size_of(previous);
    !current.is_empty() && !prior.is_empty() && current != prior
}

fn entry(raw: &Value, default_role: &str, character: &str) -> (Option<Value>, String) {
    let path = as_text(raw.get("path"));
    let role = {
        let r = as_text(raw.get("ref_role"));
        if r.is_empty() { default_role.to_string() } else { r }
    };
    let digest = as_text(raw.get("asset_hash"));
    let roles = ["identity", "material", "costume_prop", "location", "layout"];
    if path.is_empty() || digest.is_empty() || !roles.contains(&role.as_str()) {
        return (None, format!("{character} ref_pack entry is missing a path, role, or asset_hash"));
    }
    (Some(Value::Map(vec![
        ("path".into(), Value::Str(path)),
        ("ref_role".into(), Value::Str(role)),
        ("asset_hash".into(), Value::Str(digest)),
        ("character".into(), Value::Str(character.into())),
    ])), String::new())
}

fn entries(pack: &Value, character: &str) -> (Vec<Value>, Vec<String>) {
    let groups = [("views", "identity"), ("head_lock", "identity"), ("material_inserts", "material"), ("refs", "")];
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for (key, default) in groups {
        for raw in rows(pack.get(key)) {
            let (item, error) = entry(&raw, default, character);
            if !error.is_empty() {
                errors.push(error);
            } else if let Some(item) = item {
                found.push(item);
            }
        }
    }
    (found, errors)
}

fn resolve_shot(document: &Value, frame: &Value, previous: Option<&Value>, index: usize) -> Value {
    let shot = frame_id(frame, index);
    let mode = shot_mode(frame, document);
    let names: Vec<String> = characters_of(document).into_iter().map(|(n, _)| n).collect();
    let mut found = Vec::new();
    let mut errors = Vec::new();
    let chars = characters_of(document);
    for name in on_screen(frame, &names) {
        let Some((_, spec)) = chars.iter().find(|(n, _)| n == &name) else { continue };
        let Some(pack) = pack_of(spec) else { continue };
        if as_text(pack.get("asset_hash")).is_empty() {
            errors.push(format!("{name} ref_pack has no asset_hash"));
            continue;
        }
        let (rows, row_errors) = entries(&pack, &name);
        found.extend(rows);
        errors.extend(row_errors);
    }
    let fresh = new_angle(frame, previous);
    let mut warnings = Vec::new();
    let mut kept = Vec::new();
    for item in &found {
        let role = item.get_str("ref_role");
        if fresh && role == "layout" {
            warnings.push(warning_row(
                "LAYOUT_REF_ON_NEW_ANGLE",
                Some(&shot),
                &format!("layout ref {} is excluded on a new-angle shot", item.get_str("path")),
                "drop the layout ref, or cut back to the plate",
                Some(&item.get_str("character")),
            ));
            continue;
        }
        kept.push(item.clone());
    }
    let mut dropped = Vec::new();
    let mut emitted = kept.clone();
    if (mode == "start_frame" || mode == "first_last") && !kept.is_empty() {
        emitted.clear();
        for item in &kept {
            let mut row = item.as_map().cloned().unwrap_or_default();
            row.push(("code".into(), Value::Str("REFS_DROPPED_BY_CHAIN".into())));
            dropped.push(Value::Map(row));
        }
        warnings.push(warning_row(
            "REFS_DROPPED_BY_CHAIN",
            Some(&shot),
            &format!("Seedance startImage and referenceImages are mutually exclusive; references dropped on {shot}"),
            "keep the start frame, or switch the shot to refs_only",
            None,
        ));
    }
    let mut result = vec![
        ("shot".into(), Value::Str(shot)),
        ("mode".into(), Value::Str(mode.clone())),
        ("status".into(), Value::Str(if errors.is_empty() { "PROPOSED".into() } else { "NOT_COMPUTABLE".into() })),
        ("references".into(), Value::List(emitted.iter().map(|i| Value::Str(i.get_str("path"))).collect())),
        ("roles".into(), Value::List(emitted.iter().map(|i| Value::Str(i.get_str("ref_role"))).collect())),
        ("dropped".into(), Value::List(dropped)),
        ("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())),
        ("warnings".into(), Value::List(warnings)),
    ];
    if mode == "first_last" {
        result.push(("end_image".into(), Value::Map(vec![
            ("field".into(), Value::Str("last_frame".into())),
            ("supported".into(), Value::Bool(false)),
            ("reason".into(), Value::Str("Keyframe create_movie schema has startImage and no end-image field".into())),
        ])));
    }
    Value::Map(result)
}

fn frames_of(document: &Value) -> Vec<Value> {
    match document.get("frames") {
        Some(Value::List(items)) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn resolve(document: &Value, frames: &[Value]) -> Value {
    let mut shots = Vec::new();
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let mut previous: Option<Value> = None;
    for (index, frame) in frames.iter().enumerate() {
        let shot = resolve_shot(document, frame, previous.as_ref(), index + 1);
        if let Some(Value::List(items)) = shot.get("warnings") {
            warnings.extend(items.iter().filter(|i| i.as_map().is_some()).cloned());
        }
        if let Some(Value::List(items)) = shot.get("errors") {
            errors.extend(items.iter().map(py_str).map(Value::Str));
        }
        shots.push(shot);
        previous = Some(frame.clone());
    }
    let failed = !errors.is_empty() || shots.iter().any(|s| s.get_str("status") == "NOT_COMPUTABLE");
    Value::Map(vec![
        ("status".into(), Value::Str(if failed { "NOT_COMPUTABLE".into() } else { "PROPOSED".into() })),
        ("authority".into(), Value::Str("PROPOSED".into())),
        ("pack_hashes".into(), pack_hashes(document)),
        ("shots".into(), Value::List(shots)),
        ("warnings".into(), Value::List(warnings)),
        ("errors".into(), Value::List(errors)),
    ])
}

fn shared_pack(documents: &[Value]) -> Value {
    if documents.is_empty() {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("errors".into(), Value::List(vec![Value::Str("no movies".into())])),
            ("packs".into(), Value::Map(vec![])),
        ]);
    }
    let hashes: Vec<Value> = documents.iter().map(pack_hashes).collect();
    if hashes.iter().any(|h| h != &hashes[0]) {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("code".into(), Value::Str("PACK_SPLIT".into())),
            ("errors".into(), Value::List(vec![Value::Str("ref_pack asset_hash differs across movies".into())])),
            ("packs".into(), Value::List(hashes)),
        ]);
    }
    Value::Map(vec![
        ("status".into(), Value::Str("PROPOSED".into())),
        ("authority".into(), Value::Str("PROPOSED".into())),
        ("packs".into(), hashes[0].clone()),
        ("errors".into(), Value::List(vec![])),
    ])
}

fn pack_warnings(document: &Value, frames: &[Value]) -> Value {
    let chars = characters_of(document);
    let has_pack = chars.iter().any(|(_, spec)| pack_of(spec).is_some());
    let hashes = pack_hashes(document);
    let empty_hash = matches!(hashes, Value::Map(ref m) if m.is_empty());
    if empty_hash && !has_pack {
        return Value::List(vec![]);
    }
    let report = resolve(document, frames);
    let mut warnings = Vec::new();
    if let Some(Value::List(items)) = report.get("warnings") {
        warnings.extend(items.iter().filter(|i| i.as_map().is_some()).cloned());
    }
    if let Some(Value::List(items)) = report.get("errors") {
        for error in items {
            warnings.push(warning_row(
                "REF_PACK_INCOMPLETE",
                None,
                &py_str(error),
                "set path, ref_role, and asset_hash on every pack entry",
                None,
            ));
        }
    }
    Value::List(warnings)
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
        _ => frames_of(&document),
    };
    let result = match call.as_str() {
        "pack_hashes" => pack_hashes(&document),
        "shot_mode" => Value::Str(shot_mode(payload.get("frame").unwrap_or(&Value::Map(vec![])), &document)),
        "resolve_shot" => resolve_shot(
            &document,
            payload.get("frame").unwrap_or(&Value::Map(vec![])),
            payload.get("previous"),
            payload.get("index").and_then(|v| match v { Value::Int(n) => Some(*n as usize), _ => None }).unwrap_or(1),
        ),
        "resolve" => resolve(&document, &frames),
        "shared_pack" => {
            let docs = match payload.get("documents") {
                Some(Value::List(items)) => items.clone(),
                _ => vec![],
            };
            shared_pack(&docs)
        }
        "pack_warnings" => pack_warnings(&document, &frames),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
