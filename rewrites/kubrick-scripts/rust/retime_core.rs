fn as_float(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Bool(_)) | None | Some(Value::Null) => None,
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        Some(Value::Str(s)) => s.parse().ok(),
        _ => None,
    }
}

fn py_round(n: f64, digits: i32) -> f64 {
    let p = 10f64.powi(digits);
    let scaled = n * p;
    let floor = scaled.floor();
    let frac = scaled - floor;
    let rounded = if (frac - 0.5).abs() < 1e-9 {
        if (floor as i64) % 2 == 0 { floor } else { floor + 1.0 }
    } else if frac > 0.5 {
        floor + 1.0
    } else {
        floor
    };
    rounded / p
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

fn shot_name(frame: &Value, index: usize) -> String {
    match frame_field(frame, "shot_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => frame_id(frame, index),
    }
}

fn shot_labels(frame: &Value, index: usize) -> Vec<String> {
    let mut labels = vec![frame_id(frame, index)];
    if let Some(Value::Str(raw)) = frame_field(frame, "shot_id") {
        if !raw.trim().is_empty() && !labels.iter().any(|s| s == raw.trim()) {
            labels.push(raw.trim().to_string());
        }
    }
    labels
}

fn chain_source(frame: &Value) -> Option<String> {
    match frame_field(frame, "join") {
        Some(Value::Map(_)) => match frame_field(frame, "join").and_then(|j| j.get("chain_from")) {
            Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        },
        _ => None,
    }
}

fn planned_duration(frame: &Value) -> f64 {
    for key in ["duration_seconds", "durationSeconds", "duration"] {
        if let Some(parsed) = as_float(frame_field(frame, key)) {
            return parsed;
        }
    }
    8.0
}

fn warning(code: &str, shot: &str, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), Value::Str(shot.into())),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn duration_warnings(frames: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        let index = i + 1;
        let keys = ["duration_seconds", "durationSeconds", "duration"];
        if keys.iter().any(|key| as_float(frame_field(frame, key)).is_some()) {
            continue;
        }
        let shot = frame_id(frame, index);
        let text = format!("shot {shot} has no duration; using {}s", py_float(planned_duration(frame)));
        found.push(warning("DURATION_MISSING", &shot, &text, "set duration_seconds on the frame"));
    }
    found
}

fn leading_action(frame: &Value) -> String {
    for key in ["action", "prompt"] {
        if let Some(Value::Str(value)) = frame_field(frame, key) {
            if !value.trim().is_empty() {
                return value.split(';').next().unwrap_or("").to_string();
            }
        }
    }
    String::new()
}

fn word_exits(text: &str) -> bool {
    let folded = text.to_lowercase();
    let bytes = folded.as_bytes();
    let mut i = 0;
    while i + 5 <= bytes.len() {
        if folded[i..].starts_with("exits") {
            let before = i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let after = i + 5 == bytes.len() || !(bytes[i + 5].is_ascii_alphanumeric() || bytes[i + 5] == b'_');
            if before && after {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn opens_with_exit(frame: &Value) -> bool {
    if let Some(Value::Str(declared)) = frame_field(frame, "opens_with") {
        let folded = declared.trim().to_lowercase();
        if ["exit", "exits", "walks out", "leaves frame"].contains(&folded.as_str()) {
            return true;
        }
    }
    let folded = leading_action(frame).to_lowercase();
    if word_exits(&folded) {
        return true;
    }
    ["walks out", "walk out", "leaves frame", "leave frame"].iter().any(|p| folded.contains(p))
}

fn caps_for(provider: &str) -> Result<Value, String> {
    provider_capabilities(Some(provider), None, None, None)
}

fn cap_number(caps: &Value, key: &str) -> Option<f64> {
    as_number(caps.get(key)).or_else(|| as_float(caps.get(key)))
}

fn cap_true(caps: &Value, key: &str) -> bool {
    matches!(caps.get(key), Some(Value::Bool(true)))
}

fn positive_bound(caps: &Value, key: &str) -> f64 {
    match cap_number(caps, key) {
        Some(n) if n > 0.0 => n,
        _ => 0.0,
    }
}

fn generation_seconds(planned: f64, chained: bool, exit_open: bool, caps: &Value) -> (f64, f64) {
    let hold = if chained && !exit_open { positive_bound(caps, "start_frame_hold_seconds") } else { 0.0 };
    let floor = positive_bound(caps, "min_duration_seconds");
    let mut generated = py_round((planned + hold).max(floor), 4);
    if cap_true(caps, "duration_integer") {
        generated = (generated - 1e-9).ceil();
    }
    (generated, hold)
}

fn take_id(take: &Value) -> Option<String> {
    match take.get("take_id") {
        Some(Value::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn select_take(matches: &[Value], labels: &[String], shot: &str, overrides: &[(String, String)]) -> (Option<Value>, Option<Value>) {
    let mut ordered = labels.to_vec();
    ordered.sort();
    for label in &ordered {
        if let Some((_, wanted)) = overrides.iter().find(|(k, _)| k == label) {
            for take in matches {
                if take_id(take).as_deref() == Some(wanted.as_str()) {
                    return (Some(take.clone()), None);
                }
            }
            return (None, Some(warning(
                "TAKE_NOT_FOUND",
                shot,
                &format!("shot {shot} has no take {wanted}"),
                "check --take against take_id values in takes.yaml",
            )));
        }
    }
    let selected: Vec<Value> = matches.iter().filter(|t| matches!(t.get("selected"), Some(Value::Bool(true)))).cloned().collect();
    if selected.len() > 1 {
        return (None, Some(warning(
            "TAKE_AMBIGUOUS",
            shot,
            &format!("shot {shot} has {} takes marked selected", selected.len()),
            "set selected true on exactly one take for this shot",
        )));
    }
    if selected.len() == 1 {
        return (Some(selected[0].clone()), None);
    }
    if matches.is_empty() {
        return (None, None);
    }
    if matches.len() == 1 {
        return (Some(matches[0].clone()), None);
    }
    (None, Some(warning(
        "TAKE_AMBIGUOUS",
        shot,
        &format!("shot {shot} has several takes and none is selected"),
        "set selected true on exactly one take for this shot",
    )))
}

fn usable(take: &Value, planned: f64) -> bool {
    let Some(trim) = take.get("trim").filter(|v| v.as_map().is_some()) else { return false };
    let (Some(start), Some(end)) = (as_number(trim.get("in")), as_number(trim.get("out"))) else { return false };
    end - start + 1e-9 >= planned
}

fn take_for(takes: &[Value], frame: &Value, index: usize, planned: f64, overrides: &[(String, String)]) -> Result<Option<Value>, String> {
    let labels = shot_labels(frame, index);
    let matches: Vec<Value> = takes.iter().filter(|take| {
        take.get("shot").and_then(|v| v.as_str()).map(|s| labels.iter().any(|l| l == s.trim())).unwrap_or(false)
    }).cloned().collect();
    let has_override = labels.iter().any(|label| overrides.iter().any(|(k, _)| k == label));
    if !has_override && !matches.iter().any(|take| matches!(take.get("selected"), Some(Value::Bool(true)))) {
        for take in &matches {
            if usable(take, planned) {
                return Ok(Some(take.clone()));
            }
        }
        return Ok(None);
    }
    let (chosen, issue) = select_take(&matches, &labels, &frame_id(frame, index), overrides);
    if let Some(issue) = issue {
        let code = issue.get_str("code");
        let message = issue.get_str("message");
        return Err(format!("{code}: {message}"));
    }
    let Some(chosen) = chosen else { return Ok(None) };
    if !usable(&chosen, planned) {
        return Err(format!(
            "TAKE_UNUSABLE: selected take {} for shot {} has no trim covering {}s",
            py_str(chosen.get("take_id").unwrap_or(&Value::Null)),
            frame_id(frame, index),
            py_float(planned)
        ));
    }
    Ok(Some(chosen))
}

fn separate(frame: &Value, caps: &Value, threshold: f64, reused: bool) -> bool {
    if reused || chain_source(frame).is_some() {
        return true;
    }
    if cap_true(caps, "is_multi_shot_single_clip") && planned_duration(frame) <= threshold {
        return true;
    }
    !cap_true(caps, "multi_shot")
}

fn too_long(provider: &str, caps: &Value, generated: f64) -> Option<String> {
    let maximum = cap_number(caps, "max_duration_seconds")?;
    if maximum <= 0.0 || generated <= maximum {
        return None;
    }
    Some(format!(
        "NO_FEASIBLE_PLAN generated {}s exceeds {provider} maximum {}s",
        py_float(generated),
        py_float(maximum)
    ))
}

fn clip_seconds(caps: &Value, planned_sum: f64) -> f64 {
    let floor = cap_number(caps, "min_duration_seconds").unwrap_or(0.0);
    py_round(planned_sum.max(floor), 4)
}

fn num_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.is_finite() && n.abs() < 1e15 {
        // Keep YAML/JSON floats as 2.0 like Python floats from round().
        Value::Float(n)
    } else {
        Value::Float(n)
    }
}

fn edit_row(shot: &str, source: &str, start: f64, end: f64) -> Value {
    Value::Map(vec![
        ("shot".into(), Value::Str(shot.into())),
        ("source".into(), Value::Str(source.into())),
        ("in".into(), num_value(start)),
        ("out".into(), num_value(end)),
    ])
}

fn entry(shot: &str, frame_key: &str, mode: &str, start: f64, end: f64, planned: f64, generated: f64, clip_id: Option<&str>) -> Value {
    let mut row = vec![
        ("shot".into(), Value::Str(shot.into())),
        ("frame_id".into(), Value::Str(frame_key.into())),
        ("mode".into(), Value::Str(mode.into())),
        ("edit_in".into(), num_value(start)),
        ("edit_out".into(), num_value(end)),
        ("planned_seconds".into(), num_value(planned)),
        ("generated_seconds".into(), num_value(generated)),
    ];
    if let Some(clip) = clip_id {
        row.push(("clip_id".into(), Value::Str(clip.into())));
    }
    Value::Map(row)
}

fn frames_of(document: &Value) -> Vec<Value> {
    match document.get("frames") {
        Some(Value::List(items)) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn threshold(document: &Value, caps: &Value) -> f64 {
    if let Some(n) = as_number(document.get("short_beat_threshold_seconds")) {
        return n;
    }
    cap_number(caps, "short_beat_threshold_seconds").unwrap_or(2.0)
}

fn closed_retime(provider: &str, code: &str, message: &str, extra: Vec<(String, Value)>) -> Value {
    let mut payload = vec![
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("authority".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("action".into(), Value::Str("retime".into())),
        ("provider".into(), Value::Str(provider.into())),
        ("code".into(), Value::Str(code.into())),
        ("message".into(), Value::Str(message.into())),
    ];
    payload.extend(extra);
    Value::Map(payload)
}

fn note(missing: Vec<Value>, mut payload: Value) -> Value {
    if !missing.is_empty() {
        if let Value::Map(map) = &mut payload {
            map_set(map, "prep_warnings", Value::List(missing));
        }
    }
    payload
}

fn unknown_override(overrides: &[(String, String)], known: &[String]) -> Option<String> {
    let mut unknown: Vec<String> = overrides.iter().map(|(k, _)| k.clone()).filter(|k| !known.iter().any(|n| n == k)).collect();
    unknown.sort();
    if unknown.is_empty() {
        None
    } else {
        Some(format!("--take names shot(s) not on the storyboard: {}", unknown.join(", ")))
    }
}

fn edited_runtime(edits: &[Value]) -> f64 {
    let mut total = 0.0;
    for edit in edits {
        let start = as_number(edit.get("in")).unwrap_or(0.0);
        let end = as_number(edit.get("out"));
        let width = end.unwrap_or(start) - start;
        total = py_round(total + py_round(width, 4), 4);
    }
    total
}

fn accepted(document: &Value, flag: bool) -> bool {
    flag || matches!(document.get("accept_clock_delta"), Some(Value::Bool(true)))
}

fn retime(document: &Value, provider: &str, takes: &[Value], accept_clock_delta: bool, overrides: &[(String, String)]) -> Result<Value, String> {
    let name = {
        let trimmed = provider.trim().to_lowercase();
        if trimmed.is_empty() { "generic".to_string() } else { trimmed }
    };
    let caps = caps_for(&name)?;
    if !cap_true(&caps, "video") {
        return Ok(closed_retime(&name, "NO_FEASIBLE_PLAN", &format!("provider {name} does not support video"), vec![]));
    }
    let frames = frames_of(document);
    if frames.is_empty() {
        return Ok(closed_retime(&name, "NO_FEASIBLE_PLAN", "retime needs at least one frame", vec![]));
    }
    let mut known = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        known.extend(shot_labels(frame, i + 1));
    }
    if let Some(message) = unknown_override(overrides, &known) {
        return Ok(closed_retime(&name, "TAKE_NOT_FOUND", &message, vec![]));
    }
    let missing = duration_warnings(&frames);
    let usable_takes: Vec<Value> = takes.iter().filter(|t| t.as_map().is_some()).cloned().collect();
    let limit = threshold(document, &caps);
    let script = py_round(frames.iter().map(planned_duration).sum(), 4);
    match assemble(&frames, &name, &caps, &usable_takes, limit, overrides) {
        Err(message) => {
            let code = if message.starts_with("TAKE_") {
                message.split(':').next().unwrap_or("NO_FEASIBLE_PLAN").to_string()
            } else {
                "NO_FEASIBLE_PLAN".to_string()
            };
            Ok(note(missing, closed_retime(&name, &code, &message, vec![("script_clock".into(), num_value(script))])))
        }
        Ok((generation, edits, generated_clock)) => {
            let final_clock = edited_runtime(&edits);
            let delta = py_round(final_clock - script, 4);
            if delta.abs() > 1e-6 && !accepted(document, accept_clock_delta) {
                return Ok(note(missing, closed_retime(
                    &name,
                    "CLOCK_DELTA_UNACCEPTED",
                    &format!(
                        "script clock {} and final clock {} differ by {}; set accept_clock_delta to continue",
                        py_float(script),
                        py_float(final_clock),
                        py_float(delta)
                    ),
                    vec![
                        ("script_clock".into(), num_value(script)),
                        ("final_clock".into(), num_value(final_clock)),
                        ("generated_clock".into(), num_value(generated_clock)),
                        ("delta".into(), num_value(delta)),
                        ("generation_plan".into(), Value::List(generation)),
                        ("edit_plan".into(), Value::List(edits)),
                    ],
                )));
            }
            Ok(note(missing, Value::Map(vec![
                ("status".into(), Value::Str("PROPOSED".into())),
                ("authority".into(), Value::Str("PROPOSED".into())),
                ("action".into(), Value::Str("retime".into())),
                ("provider".into(), Value::Str(name)),
                ("script_clock".into(), num_value(script)),
                ("final_clock".into(), num_value(final_clock)),
                ("generated_clock".into(), num_value(generated_clock)),
                ("delta".into(), num_value(delta)),
                ("accept_clock_delta".into(), Value::Bool(accepted(document, accept_clock_delta))),
                ("generation_plan".into(), Value::List(generation)),
                ("edit_plan".into(), Value::List(edits)),
            ])))
        }
    }
}

fn assemble(frames: &[Value], provider: &str, caps: &Value, takes: &[Value], limit: f64, overrides: &[(String, String)]) -> Result<(Vec<Value>, Vec<Value>, f64), String> {
    let mut groups: Vec<Vec<(usize, Value, Option<Value>)>> = Vec::new();
    let mut current: Vec<(usize, Value, Option<Value>)> = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        let index = i + 1;
        let planned = planned_duration(frame);
        let take = take_for(takes, frame, index, planned, overrides)?;
        let reused = take.is_some();
        if separate(frame, caps, limit, reused) {
            if !current.is_empty() {
                groups.push(current);
                current = Vec::new();
            }
            groups.push(vec![(index, frame.clone(), take)]);
            continue;
        }
        current.push((index, frame.clone(), None));
    }
    if !current.is_empty() {
        groups.push(current);
    }
    let mut generation = Vec::new();
    let mut edits = Vec::new();
    let mut generated_clock = 0.0;
    let mut clip_index = 0;
    for group in groups {
        if group.len() == 1 {
            let (row, edit, generated) = one_shot(provider, caps, group[0].0, &group[0].1, group[0].2.as_ref())?;
            generation.push(row);
            edits.push(edit);
            generated_clock = py_round(generated_clock + generated, 4);
            continue;
        }
        clip_index += 1;
        let (rows, shared, generated) = shared_clip(provider, caps, &group, &format!("clip-{clip_index}"))?;
        generation.extend(rows);
        edits.extend(shared);
        generated_clock = py_round(generated_clock + generated, 4);
    }
    Ok((generation, edits, generated_clock))
}

fn one_shot(provider: &str, caps: &Value, index: usize, frame: &Value, take: Option<&Value>) -> Result<(Value, Value, f64), String> {
    let planned = planned_duration(frame);
    let shot = shot_name(frame, index);
    let frame_key = frame_id(frame, index);
    if let Some(take) = take {
        let window = take.get("trim").filter(|v| v.as_map().is_some());
        let start = window.and_then(|w| as_number(w.get("in"))).unwrap_or(0.0);
        let end = window.and_then(|w| as_number(w.get("out"))).unwrap_or(planned);
        let origin = match take.get("source_clip") {
            Some(Value::Str(s)) if !s.trim().is_empty() => s.trim().to_string(),
            _ => shot.clone(),
        };
        return Ok((
            entry(&shot, &frame_key, "reuse_take", start, end, planned, 0.0, None),
            edit_row(&shot, &origin, start, end),
            0.0,
        ));
    }
    let (generated, hold) = generation_seconds(planned, chain_source(frame).is_some(), opens_with_exit(frame), caps);
    let start = hold;
    let end = py_round(hold + planned, 4);
    if let Some(blocked) = too_long(provider, caps, generated) {
        return Err(blocked);
    }
    Ok((
        entry(&shot, &frame_key, "new_generation", start, end, planned, generated, None),
        edit_row(&shot, "generate", start, end),
        generated,
    ))
}

fn shared_clip(provider: &str, caps: &Value, members: &[(usize, Value, Option<Value>)], clip_id: &str) -> Result<(Vec<Value>, Vec<Value>, f64), String> {
    let planned_sum = py_round(members.iter().map(|(_, frame, _)| planned_duration(frame)).sum(), 4);
    let generated = clip_seconds(caps, planned_sum);
    if let Some(blocked) = too_long(provider, caps, generated) {
        return Err(blocked);
    }
    let mut rows = Vec::new();
    let mut edits = Vec::new();
    let mut cursor = 0.0;
    for (index, frame, _) in members {
        let planned = planned_duration(frame);
        let end = py_round(cursor + planned, 4);
        let shot = shot_name(frame, *index);
        rows.push(entry(&shot, &frame_id(frame, *index), "in_multi_shot_clip", cursor, end, planned, generated, Some(clip_id)));
        edits.push(edit_row(&shot, clip_id, cursor, end));
        cursor = end;
    }
    Ok((rows, edits, generated))
}

fn load_takes(path: Option<&str>) -> Result<Vec<Value>, String> {
    let Some(path) = path.filter(|p| !p.is_empty()) else { return Ok(vec![]) };
    let loaded = load_structured(path, None)?;
    match loaded {
        Value::List(items) => Ok(items.into_iter().filter(|i| i.as_map().is_some()).collect()),
        Value::Map(_) => match loaded.get("takes") {
            Some(Value::List(items)) => Ok(items.iter().filter(|i| i.as_map().is_some()).cloned().collect()),
            _ => Ok(vec![]),
        },
        _ => Ok(vec![]),
    }
}

fn parse_take_overrides(values: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut found: Vec<(String, String)> = Vec::new();
    for value in values {
        let (shot, wanted, sep) = match value.split_once('=') {
            Some((a, b)) => (a.trim().to_string(), b.trim().to_string(), true),
            None => (value.trim().to_string(), String::new(), false),
        };
        if !sep || shot.is_empty() || wanted.is_empty() {
            return Err(format!("--take expects <shot>=<take_id>, got '{value}'"));
        }
        if let Some(prev) = found.iter().find(|(k, _)| k == &shot) {
            if prev.1 != wanted {
                return Err(format!("--take gives shot {shot} two takes: {}, {wanted}", prev.1));
            }
        } else {
            found.push((shot, wanted));
        }
    }
    Ok(found)
}
