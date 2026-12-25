include!("../common.rs");
include!("../schema.rs");

fn jsonschema_present() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "import jsonschema"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn normalize_provider(provider: Option<&str>) -> String {
    let name = provider.unwrap_or("generic").trim().to_lowercase();
    if name.is_empty() { "generic".into() } else { name }
}

fn base_caps(provider: Option<&str>) -> Value {
    let name = normalize_provider(provider);
    let keyframe_notes = "Seedance 2.5: startImage and referenceImages are mutually exclusive; references dropped on shot {shot}";
    match name.as_str() {
        "generic" => Value::Map(vec![
            ("image".into(), Value::Bool(true)),
            ("video".into(), Value::Bool(true)),
            ("max_duration_seconds".into(), Value::Float(16.0)),
            ("camera_motion".into(), Value::Bool(true)),
            ("dialogue_audio".into(), Value::Bool(false)),
            ("multi_shot".into(), Value::Bool(true)),
            ("physics_hints".into(), Value::Bool(true)),
            ("identity_lock".into(), Value::Bool(true)),
            ("negative_prompt_effective".into(), Value::Bool(true)),
        ]),
        "flux" | "sd3" | "midjourney" => Value::Map(vec![
            ("image".into(), Value::Bool(true)),
            ("video".into(), Value::Bool(false)),
            ("max_duration_seconds".into(), Value::Float(0.0)),
            ("camera_motion".into(), Value::Bool(false)),
            ("dialogue_audio".into(), Value::Bool(false)),
            ("multi_shot".into(), Value::Bool(false)),
            ("physics_hints".into(), Value::Bool(false)),
            ("identity_lock".into(), Value::Bool(true)),
            ("negative_prompt_effective".into(), Value::Bool(true)),
        ]),
        "grok-imagine" => Value::Map(vec![
            ("image".into(), Value::Bool(true)),
            ("video".into(), Value::Bool(true)),
            ("max_duration_seconds".into(), Value::Float(8.0)),
            ("camera_motion".into(), Value::Bool(true)),
            ("dialogue_audio".into(), Value::Bool(false)),
            ("multi_shot".into(), Value::Bool(false)),
            ("physics_hints".into(), Value::Bool(true)),
            ("identity_lock".into(), Value::Bool(true)),
            ("negative_prompt_effective".into(), Value::Bool(true)),
        ]),
        "keyframe" => Value::Map(vec![
            ("image".into(), Value::Bool(true)),
            ("video".into(), Value::Bool(true)),
            ("min_duration_seconds".into(), Value::Float(4.0)),
            ("max_duration_seconds".into(), Value::Float(30.0)),
            ("duration_integer".into(), Value::Bool(true)),
            ("camera_motion".into(), Value::Bool(true)),
            ("dialogue_audio".into(), Value::Bool(true)),
            ("multi_shot".into(), Value::Bool(true)),
            ("physics_hints".into(), Value::Bool(true)),
            ("identity_lock".into(), Value::Bool(true)),
            ("is_multi_shot_single_clip".into(), Value::Bool(true)),
            ("short_beat_threshold_seconds".into(), Value::Float(2.0)),
            ("start_frame_hold_seconds".into(), Value::Float(1.6)),
            ("exclusive_inputs".into(), Value::List(vec![Value::List(vec![Value::Str("startImage".into()), Value::Str("referenceImages".into())])])),
            ("exclusivity_notes".into(), Value::Map(vec![("startImage|referenceImages".into(), Value::Str(keyframe_notes.into()))])),
            ("negative_prompt_effective".into(), Value::Bool(false)),
        ]),
        _ => Value::Map(vec![
            ("image".into(), Value::Bool(true)),
            ("video".into(), Value::Bool(false)),
            ("max_duration_seconds".into(), Value::Float(0.0)),
            ("camera_motion".into(), Value::Bool(false)),
            ("dialogue_audio".into(), Value::Bool(false)),
            ("multi_shot".into(), Value::Bool(false)),
            ("physics_hints".into(), Value::Bool(false)),
            ("identity_lock".into(), Value::Bool(true)),
            ("negative_prompt_effective".into(), Value::Bool(false)),
            ("unknown_provider".into(), Value::Bool(true)),
        ]),
    }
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
    if month < 1 || month > 12 || day < 1 || day > 31 {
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

fn date_days(a: (i32, u32, u32), b: (i32, u32, u32)) -> i32 {
    days_from_civil(a.0, a.1, a.2) - days_from_civil(b.0, b.1, b.2)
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

fn require_calendar_date(value: Option<&Value>, label: &str) -> Result<(i32, u32, u32), String> {
    parse_iso_date(value).ok_or_else(|| format!("{label} {} is not a calendar date", value.map(py_repr_value).unwrap_or_else(|| "None".into())))
}

fn require_dates(loaded: &Value) -> Result<(), String> {
    let Some(Value::Map(providers)) = loaded.get("providers") else { return Ok(()) };
    for (name, record) in providers {
        if record.as_map().is_none() {
            continue;
        }
        if let Some(pricing) = record.get("pricing").filter(|v| v.as_map().is_some()) {
            require_calendar_date(pricing.get("observed_on"), &format!("pricing for {name} observed_on"))?;
        }
        let Some(Value::Map(models)) = record.get("models") else { continue };
        for (model, spec) in models {
            let Some(Value::List(blocks)) = spec.get("blocks") else { continue };
            let label = format!("capability block for {model} verified_on");
            for block in blocks {
                if block.as_map().is_some() {
                    require_calendar_date(block.get("verified_on"), &label)?;
                }
            }
        }
    }
    Ok(())
}

fn first_schema_message(instance: &Value, schema: &Value, schema_path: &Path) -> Option<String> {
    let mut errors = Vec::new();
    let mut loaded = Vec::new();
    let dir = schema_path.parent().unwrap_or(Path::new("."));
    validate_schema(instance, schema, schema, dir, &mut loaded, &mut Vec::new(), &mut errors);
    errors.first().map(|e| e.message.clone())
}

fn load_model_capabilities(path: Option<&str>) -> Result<Value, String> {
    if !jsonschema_present() {
        return Err("IMPORT".into());
    }
    let root = skill_root();
    let target = path.map(PathBuf::from).unwrap_or_else(|| root.join("assets/models/capabilities.yaml"));
    let schema_path = root.join("schemas/model-capabilities.schema.json");
    let text = fs::read_to_string(&target).map_err(|e| e.to_string())?;
    let loaded = parse_yaml(&text).map_err(|e| e.to_string())?;
    let schema = parse_json(&fs::read_to_string(&schema_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if loaded.as_map().is_none() {
        return Err("model capabilities must be an object".into());
    }
    if let Some(message) = first_schema_message(&loaded, &schema, &schema_path) {
        return Err(format!("model capabilities schema invalid: {message}"));
    }
    require_dates(&loaded)?;
    Ok(loaded)
}

fn provider_record(provider: Option<&str>, path: Option<&str>) -> Result<Option<Value>, String> {
    match load_model_capabilities(path) {
        Err(err) if err == "IMPORT" => {
            if path.is_some() {
                Err("IMPORT".into())
            } else {
                Ok(None)
            }
        }
        Err(err) => Err(err),
        Ok(loaded) => {
            let name = normalize_provider(provider);
            Ok(loaded.get("providers").and_then(|p| p.get(&name)).filter(|v| v.as_map().is_some()).cloned())
        }
    }
}

fn text_field(source: Option<&Value>, key: &str) -> Option<String> {
    match source?.get(key) {
        Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn default_model(provider: Option<&str>, path: Option<&str>) -> Result<Value, String> {
    Ok(provider_record(provider, path)?.and_then(|r| text_field(Some(&r), "default_model")).map(Value::Str).unwrap_or(Value::Null))
}

fn pricing_for(provider: Option<&str>, path: Option<&str>) -> Result<Value, String> {
    let Some(record) = provider_record(provider, path)? else { return Ok(Value::Null) };
    match record.get("pricing") {
        Some(Value::Map(items)) => Ok(Value::Map(items.clone())),
        _ => Ok(Value::Null),
    }
}

fn model_blocks(provider: Option<&str>, model: &str, path: Option<&str>) -> Result<Value, String> {
    let Some(record) = provider_record(provider, path)? else { return Ok(Value::List(vec![])) };
    let Some(spec) = record.get("models").and_then(|m| m.get(model)).filter(|v| v.as_map().is_some()) else {
        return Ok(Value::List(vec![]));
    };
    let Some(Value::List(raw)) = spec.get("blocks") else { return Ok(Value::List(vec![])) };
    Ok(Value::List(raw.iter().filter(|i| i.as_map().is_some()).cloned().collect()))
}

fn ordered_blocks(blocks: &[Value], mode: Option<&str>) -> Vec<Value> {
    let plain: Vec<Value> = blocks.iter().filter(|b| text_field(Some(b), "input_mode").is_none()).cloned().collect();
    let modal: Vec<Value> = blocks.iter().filter(|b| mode.is_some() && text_field(Some(b), "input_mode").as_deref() == mode).cloned().collect();
    let mut ordered = Vec::new();
    for group in [plain, modal] {
        ordered.extend(group.iter().filter(|b| b.get("source").and_then(|v| v.as_str()) == Some("vendor_claim")).cloned());
        ordered.extend(group.iter().filter(|b| b.get("source").and_then(|v| v.as_str()) == Some("observed")).cloned());
    }
    ordered
}

fn apply_block(base: &mut Value, block: &Value) {
    let skip = ["source", "verified_on", "input_mode", "max_references", "native_audio"];
    let Some(items) = block.as_map() else { return };
    let Value::Map(map) = base else { return };
    for (key, value) in items {
        if skip.iter().any(|s| *s == key) {
            continue;
        }
        if map.iter().any(|(k, _)| k == key) {
            map_set(map, key, value.clone());
        }
    }
}

fn resolved_model(provider: &str, model: Option<&str>, path: Option<&str>) -> Result<(Option<String>, Vec<Value>), String> {
    let named = model.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let name = match named {
        Some(n) => Some(n),
        None => match default_model(Some(provider), path)? {
            Value::Str(s) => Some(s),
            _ => None,
        },
    };
    let Some(name) = name else { return Ok((None, vec![])) };
    let blocks = match model_blocks(Some(provider), &name, path)? {
        Value::List(items) => items,
        _ => vec![],
    };
    Ok((Some(name), blocks))
}

fn provider_capabilities(provider: Option<&str>, model: Option<&str>, input_mode: Option<&str>, path: Option<&str>) -> Result<Value, String> {
    let mut base = base_caps(provider);
    let name = normalize_provider(provider);
    let (_model, blocks) = resolved_model(&name, model, path)?;
    let mode = input_mode.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    for block in ordered_blocks(&blocks, mode.as_deref()) {
        apply_block(&mut base, &block);
    }
    Ok(base)
}

fn as_number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    }
}

fn py_float(n: f64) -> String {
    if n.fract() == 0.0 && n.is_finite() { format!("{n:.1}") } else { format!("{n}") }
}

fn duration_text(value: &Value) -> String {
    match value {
        Value::Int(n) => n.to_string(),
        Value::Float(n) => py_float(*n),
        other => py_str(other),
    }
}

fn check_image_adapt(provider: Option<&str>) -> Result<Value, String> {
    let caps = provider_capabilities(provider, None, None, None)?;
    if matches!(caps.get("image"), Some(Value::Bool(true))) {
        return Ok(Value::Null);
    }
    Ok(Value::Map(vec![
        ("code".into(), Value::Str("PROVIDER_CAPABILITY".into())),
        ("message".into(), Value::Str(format!("provider `{}` does not support image adaptation", normalize_provider(provider)))),
        ("capabilities".into(), caps),
    ]))
}

fn check_video_adapt(provider: Option<&str>, duration: Option<&Value>) -> Result<Value, String> {
    let caps = provider_capabilities(provider, None, None, None)?;
    let name = normalize_provider(provider);
    if !matches!(caps.get("video"), Some(Value::Bool(true))) {
        return Ok(Value::Map(vec![
            ("code".into(), Value::Str("PROVIDER_CAPABILITY".into())),
            ("message".into(), Value::Str(format!("provider `{name}` does not support video adaptation"))),
            ("capabilities".into(), caps),
        ]));
    }
    if let Some(duration) = duration {
        if caps.get("min_duration_seconds").is_some() {
            if let Some(min_dur) = as_number(caps.get("min_duration_seconds")) {
                if as_number(Some(duration)).unwrap_or(0.0) < min_dur {
                    return Ok(Value::Map(vec![
                        ("code".into(), Value::Str("PROVIDER_CAPABILITY".into())),
                        ("message".into(), Value::Str(format!("requested duration {}s is below `{name}` minimum {}s", duration_text(duration), py_float(min_dur)))),
                        ("capabilities".into(), caps),
                    ]));
                }
            }
        }
        let max_dur = as_number(caps.get("max_duration_seconds")).unwrap_or(0.0);
        if max_dur > 0.0 && as_number(Some(duration)).unwrap_or(0.0) > max_dur {
            return Ok(Value::Map(vec![
                ("code".into(), Value::Str("PROVIDER_CAPABILITY".into())),
                ("message".into(), Value::Str(format!("requested duration {}s exceeds `{name}` max {}s", duration_text(duration), py_float(max_dur)))),
                ("capabilities".into(), caps),
            ]));
        }
    }
    Ok(Value::Null)
}

fn check_video_shot(provider: Option<&str>, duration: &Value, wants_camera_motion: bool) -> Result<Value, String> {
    let Some(provider) = provider.filter(|s| !s.is_empty()) else { return Ok(Value::Null) };
    if normalize_provider(Some(provider)) == "generic" {
        return Ok(Value::Null);
    }
    let caps = provider_capabilities(Some(provider), None, None, None)?;
    let name = normalize_provider(Some(provider));
    if !matches!(caps.get("video"), Some(Value::Bool(true))) {
        return Ok(Value::Map(vec![
            ("code".into(), Value::Str("PROVIDER_CAPABILITY".into())),
            ("message".into(), Value::Str(format!("provider `{name}` cannot execute video shots; keep packet provider-neutral"))),
            ("capabilities".into(), caps),
        ]));
    }
    if let Some(minimum) = as_number(caps.get("min_duration_seconds")) {
        if as_number(Some(duration)).unwrap_or(0.0) < minimum {
            return Ok(Value::Map(vec![
                ("code".into(), Value::Str("PROVIDER_CAPABILITY".into())),
                ("message".into(), Value::Str(format!("shot duration {}s is below `{name}` minimum {}s", duration_text(duration), py_float(minimum)))),
                ("capabilities".into(), caps),
            ]));
        }
    }
    let max_dur = as_number(caps.get("max_duration_seconds")).unwrap_or(0.0);
    if max_dur > 0.0 && as_number(Some(duration)).unwrap_or(0.0) > max_dur {
        return Ok(Value::Map(vec![
            ("code".into(), Value::Str("PROVIDER_CAPABILITY".into())),
            ("message".into(), Value::Str(format!("shot duration {}s exceeds `{name}` max {}s", duration_text(duration), py_float(max_dur)))),
            ("capabilities".into(), caps),
        ]));
    }
    if wants_camera_motion && !matches!(caps.get("camera_motion"), Some(Value::Bool(true))) {
        return Ok(Value::Map(vec![
            ("code".into(), Value::Str("PROVIDER_CAPABILITY".into())),
            ("message".into(), Value::Str(format!("provider `{name}` does not declare camera motion support"))),
            ("capabilities".into(), caps),
        ]));
    }
    Ok(Value::Null)
}

fn today() -> (i32, u32, u32) {
    let output = std::process::Command::new("python3").args(["-c", "from datetime import date; d=date.today(); print(f'{d.year:04d}-{d.month:02d}-{d.day:02d}')"]).output().ok();
    let text = output.and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    parse_iso_date(Some(&Value::Str(text.trim().to_string()))).unwrap_or((1970, 1, 1))
}

fn reference_date(explicit: Option<&Value>, document: Option<&Value>) -> (i32, u32, u32) {
    if let Some(parsed) = parse_iso_date(explicit) {
        return parsed;
    }
    if let Some(document) = document {
        if let Some(parsed) = parse_iso_date(document.get("as_of")) {
            return parsed;
        }
    }
    today()
}

fn configured_age(explicit: Option<&Value>, document: Option<&Value>, key: &str) -> i64 {
    if let Some(Value::Int(n)) = explicit {
        return *n;
    }
    if let Some(document) = document {
        if let Some(Value::Int(n)) = document.get(key) {
            if *n >= 0 {
                return *n;
            }
        }
    }
    180
}

fn capability_warnings(provider: &str, document: Option<&Value>, as_of: Option<&Value>, max_age: Option<&Value>, path: Option<&str>) -> Result<Value, String> {
    let name = normalize_provider(Some(provider));
    let (model, blocks) = resolved_model(&name, text_field(document, "model").as_deref(), path)?;
    let Some(model) = model else { return Ok(Value::List(vec![])) };
    let when = reference_date(as_of, document);
    let age = configured_age(max_age, document, "capability_max_age_days");
    let mode = text_field(document, "input_mode");
    let mut found = Vec::new();
    for block in ordered_blocks(&blocks, mode.as_deref()) {
        let Some(verified) = parse_iso_date(block.get("verified_on")) else { continue };
        if date_days(when, verified) as i64 <= age {
            continue;
        }
        let verified_text = block.get("verified_on").map(py_str).unwrap_or_default();
        found.push(Value::Map(vec![
            ("code".into(), Value::Str("CAPABILITY_STALE".into())),
            ("shot".into(), Value::Null),
            ("message".into(), Value::Str(format!("capability block for {model} verified_on {verified_text} is older than {age} days"))),
            ("recommendation".into(), Value::Str("re-check the capability against a current generation".into())),
        ]));
    }
    Ok(Value::List(found))
}

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let provider = payload.get("provider").and_then(|v| v.as_str());
    let path = payload.get("path").and_then(|v| v.as_str());
    let model = payload.get("model").and_then(|v| v.as_str());
    let mode = payload.get("input_mode").and_then(|v| v.as_str());
    let document = payload.get("document");
    let result = match call.as_str() {
        "normalize_provider" => Ok(Value::Str(normalize_provider(provider))),
        "parse_iso_date" => Ok(parse_iso_date(payload.get("value")).map(|(y, m, d)| Value::Str(format!("{y:04}-{m:02}-{d:02}"))).unwrap_or(Value::Null)),
        "require_calendar_date" => match require_calendar_date(payload.get("value"), &payload.get_str("label")) {
            Ok((y, m, d)) => Ok(Value::Str(format!("{y:04}-{m:02}-{d:02}"))),
            Err(err) => Err(err),
        },
        "load_model_capabilities" => load_model_capabilities(path),
        "default_model" => default_model(provider, path),
        "pricing_for" => pricing_for(provider, path),
        "model_blocks" => model_blocks(provider, model.unwrap_or(""), path),
        "capabilities_for" => provider_capabilities(provider, model, mode, path),
        "provider_capabilities" => provider_capabilities(provider, model, mode, path),
        "capabilities_for_document" => provider_capabilities(provider, text_field(document, "model").as_deref(), text_field(document, "input_mode").as_deref(), path),
        "capability_warnings" => capability_warnings(provider.unwrap_or(""), document, payload.get("as_of"), payload.get("max_age_days"), path),
        "check_image_adapt" => check_image_adapt(provider),
        "check_video_adapt" => check_video_adapt(provider, payload.get("duration")),
        "check_video_shot" => check_video_shot(provider, payload.get("duration").unwrap_or(&Value::Int(0)), matches!(payload.get("wants_camera_motion"), Some(Value::Bool(true)))),
        "reference_date" => {
            let (y, m, d) = reference_date(payload.get("explicit"), document);
            Ok(Value::Str(format!("{y:04}-{m:02}-{d:02}")))
        }
        "configured_age" => Ok(Value::Int(configured_age(payload.get("explicit"), document, &payload.get_str("key")))),
        _ => Ok(Value::Null),
    };
    match result {
        Ok(value) => println!("{}", dumps_indent2(&value)),
        Err(err) if err == "IMPORT" => {
            eprintln!("ModuleNotFoundError: No module named 'jsonschema'");
            std::process::exit(1);
        }
        Err(err) => fail(&err),
    }
}
