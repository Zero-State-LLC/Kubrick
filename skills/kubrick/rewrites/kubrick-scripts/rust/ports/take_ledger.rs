include!("../common.rs");
include!("../path_safety.rs");
include!("../yaml_print.rs");

fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    format!("{quote}{s}{quote}")
}

fn frame_field<'a>(frame: &'a Value, key: &str) -> Option<&'a Value> {
    if let Some(v) = frame.get(key) {
        if !matches!(v, Value::Null) { return Some(v); }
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

fn frames_of(document: &Value) -> Vec<Value> {
    match document.get("frames") {
        Some(Value::List(items)) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn warning(code: &str, shot: &str, message: &str, recommendation: &str) -> Value {
    Value::Map(vec![
        ("code".into(), Value::Str(code.into())),
        ("shot".into(), Value::Str(shot.into())),
        ("message".into(), Value::Str(message.into())),
        ("recommendation".into(), Value::Str(recommendation.into())),
    ])
}

fn frame_place(frame: &Value) -> Option<String> {
    match frame.get("location") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => Some(raw.trim().to_string()),
        Some(Value::Map(_)) => {
            let raw = frame.get("location").unwrap();
            for key in ["id", "name"] {
                if let Some(Value::Str(value)) = raw.get(key) {
                    if !value.trim().is_empty() { return Some(value.trim().to_string()); }
                }
            }
            None
        }
        _ => None,
    }
}

fn prop_in_place(prop: &Value, place: Option<&str>) -> bool {
    let Some(place) = place else { return true };
    let Some(Value::List(raw)) = prop.get("locations") else { return true };
    let found: Vec<String> = raw.iter().filter_map(|item| item.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    found.is_empty() || found.iter().any(|n| n == place)
}

fn prop_registry(document: &Value) -> Vec<(String, Value)> {
    match document.get("props") {
        Some(Value::Map(items)) => items.iter().filter(|(_, v)| v.as_map().is_some() && v.get("states").and_then(|s| s.as_map()).is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn state_map(prop: &Value) -> Vec<(String, String)> {
    match prop.get("states") {
        Some(Value::Map(items)) => items.iter().map(|(k, v)| (k.clone(), py_str(v))).collect(),
        _ => vec![],
    }
}

fn resolve_state(states: &[(String, String)], token: &str) -> Option<String> {
    let text = token.trim();
    if states.iter().any(|(k, _)| k == text) { return Some(text.to_string()); }
    let folded = text.to_lowercase();
    let by_text: Vec<&String> = states.iter().filter(|(_, desc)| desc.to_lowercase() == folded).map(|(k, _)| k).collect();
    if by_text.len() == 1 { return Some(by_text[0].clone()); }
    let contained: Vec<&String> = states.iter().filter(|(_, desc)| folded.len() >= 4 && desc.to_lowercase().contains(&folded)).map(|(k, _)| k).collect();
    if contained.len() == 1 { return Some(contained[0].clone()); }
    None
}

fn resolve_token(states: &[(String, String)], token: &str) -> Option<String> {
    if let Some(found) = resolve_state(states, token) { return Some(found); }
    let folded = token.trim().to_lowercase();
    let hits: Vec<&String> = states.iter().filter(|(k, _)| folded.starts_with(&(k.to_lowercase() + " "))).map(|(k, _)| k).collect();
    if hits.len() == 1 { Some(hits[0].clone()) } else { None }
}

fn split_declaration(value: &str) -> Option<(String, String)> {
    let text = value.trim();
    if text.is_empty() { return None; }
    if !text.contains("->") { return Some((text.to_string(), text.to_string())); }
    let (start, end) = text.split_once("->").unwrap();
    if start.trim().is_empty() || end.trim().is_empty() || end.contains("->") { return None; }
    Some((start.trim().to_string(), end.trim().to_string()))
}

fn edges_of(prop: &Value) -> Option<Vec<(String, String)>> {
    match prop.get("transitions") {
        Some(Value::List(items)) => Some(items.iter().filter(|i| i.as_map().is_some()).map(|item| {
            (item.get("from").map(py_str).unwrap_or_default().trim().to_string(), item.get("to").map(py_str).unwrap_or_default().trim().to_string())
        }).collect()),
        _ => None,
    }
}

fn reachable(order: &[String], edges: Option<&[(String, String)]>, start: &str, end: &str) -> bool {
    if start == end { return true; }
    if let Some(edges) = edges { return edges.iter().any(|(a, b)| a == start && b == end); }
    match (order.iter().position(|s| s == start), order.iter().position(|s| s == end)) {
        (Some(i), Some(j)) => j >= i,
        _ => false,
    }
}

fn prop_errors(document: &Value, frames: &[Value]) -> Vec<String> {
    let registry = prop_registry(document);
    let mut errors = Vec::new();
    let mut carried: Vec<(String, String)> = Vec::new();
    let mut previous: Vec<(String, String)> = Vec::new();
    let mut prior_place: Option<String> = None;
    for (offset, frame) in frames.iter().enumerate() {
        let index = offset + 1;
        let shot = frame_id(frame, index);
        let place = frame_place(frame);
        if let (Some(place), Some(prior)) = (&place, &prior_place) {
            if place != prior { carried.clear(); previous.clear(); }
        }
        if place.is_some() { prior_place = place.clone(); }
        let mapping = frame_field(frame, "prop_states").filter(|v| v.as_map().is_some());
        for (prop_id, prop) in &registry {
            if !prop_in_place(prop, place.as_deref()) { continue; }
            let raw = mapping.and_then(|m| m.get(prop_id));
            let states = state_map(prop);
            if let Some(Value::Str(declared)) = raw {
                let order: Vec<String> = states.iter().map(|(k, _)| k.clone()).collect();
                let edges = edges_of(prop);
                let prev = previous.iter().find(|(k, _)| k == prop_id).map(|(_, v)| v.as_str());
                let prior = carried.iter().find(|(k, _)| k == prop_id).map(|(_, v)| v.as_str());
                let earlier = prev.unwrap_or(&shot);
                let Some((raw_start, raw_end)) = split_declaration(declared) else {
                    errors.push(format!("prop {prop_id} on {earlier} and {shot} is not reachable: declaration {} is invalid", py_repr_str(declared)));
                    continue;
                };
                let start = resolve_state(&states, &raw_start);
                let end = resolve_state(&states, &raw_end);
                if start.is_none() || end.is_none() {
                    let missing = if start.is_none() { raw_start } else { raw_end };
                    errors.push(format!("prop {prop_id} on {earlier} and {shot} is not reachable: unknown state {missing}"));
                    continue;
                }
                let start = start.unwrap();
                let end = end.unwrap();
                if let Some(prior) = prior {
                    if start != prior && !reachable(&order, edges.as_deref(), prior, &start) {
                        errors.push(format!("prop {prop_id} on {earlier} and {shot} is not reachable: start {start} does not continue end {prior}"));
                        continue;
                    }
                }
                if !reachable(&order, edges.as_deref(), &start, &end) {
                    errors.push(format!("prop {prop_id} on {earlier} and {shot} is not reachable: {start} cannot move to {end}"));
                    continue;
                }
                carried.retain(|(k, _)| k != prop_id);
                previous.retain(|(k, _)| k != prop_id);
                carried.push((prop_id.clone(), end));
                previous.push((prop_id.clone(), shot.clone()));
            } else if let Some((_, end)) = carried.iter().find(|(k, _)| k == prop_id) {
                let end = end.clone();
                carried.retain(|(k, _)| k != prop_id);
                previous.retain(|(k, _)| k != prop_id);
                carried.push((prop_id.clone(), end));
                previous.push((prop_id.clone(), shot.clone()));
            }
        }
    }
    errors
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
                if take_id(take).as_deref() == Some(wanted.as_str()) { return (Some(take.clone()), None); }
            }
            return (None, Some(warning("TAKE_NOT_FOUND", shot, &format!("shot {shot} has no take {wanted}"), "check --take against take_id values in takes.yaml")));
        }
    }
    let selected: Vec<Value> = matches.iter().filter(|t| matches!(t.get("selected"), Some(Value::Bool(true)))).cloned().collect();
    if selected.len() > 1 {
        return (None, Some(warning("TAKE_AMBIGUOUS", shot, &format!("shot {shot} has {} takes marked selected", selected.len()), "set selected true on exactly one take for this shot")));
    }
    if selected.len() == 1 { return (Some(selected[0].clone()), None); }
    if matches.is_empty() { return (None, None); }
    if matches.len() == 1 { return (Some(matches[0].clone()), None); }
    (None, Some(warning("TAKE_AMBIGUOUS", shot, &format!("shot {shot} has several takes and none is selected"), "set selected true on exactly one take for this shot")))
}

fn parse_take_overrides(values: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut found = Vec::new();
    for value in values {
        let (shot, wanted, sep) = match value.split_once('=') {
            Some((a, b)) => (a.trim().to_string(), b.trim().to_string(), true),
            None => (value.trim().to_string(), String::new(), false),
        };
        if !sep || shot.is_empty() || wanted.is_empty() {
            return Err(format!("--take expects <shot>=<take_id>, got '{value}'"));
        }
        if let Some(prev) = found.iter().find(|(k, _): &&(String, String)| k == &shot) {
            if prev.1 != wanted { return Err(format!("--take gives shot {shot} two takes: {}, {wanted}", prev.1)); }
        } else {
            found.push((shot, wanted));
        }
    }
    Ok(found)
}

fn states_of(document: &Value, prop_id: &str) -> Vec<(String, String)> {
    document.get("props").and_then(|p| p.get(prop_id)).map(state_map).unwrap_or_default()
}

fn same_state(states: &[(String, String)], left: &str, right: &str) -> bool {
    if left.trim().to_lowercase() == right.trim().to_lowercase() { return true; }
    match (resolve_token(states, left), resolve_token(states, right)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn bucket(take: Option<&Value>, key: &str, field: &str) -> Vec<(String, String)> {
    let Some(take) = take else { return vec![] };
    match take.get(key).and_then(|s| s.get(field)) {
        Some(Value::Map(items)) => items.iter().filter(|(_, v)| !py_str(v).trim().is_empty()).map(|(k, v)| (k.clone(), py_str(v))).collect(),
        _ => vec![],
    }
}

fn declared_start(frame: &Value, prop_id: &str) -> Option<String> {
    let raw = frame_field(frame, "prop_states")?;
    let value = raw.get(prop_id)?.as_str()?;
    if value.trim().is_empty() { return None; }
    if let Some((start, _)) = value.split_once("->") { Some(start.trim().to_string()) } else { Some(value.trim().to_string()) }
}

fn matches_take(takes: &[Value], frame: &Value, index: usize) -> Vec<Value> {
    let labels = shot_labels(frame, index);
    takes.iter().filter(|take| take.get("shot").and_then(|v| v.as_str()).map(|s| labels.iter().any(|l| l == s.trim())).unwrap_or(false)).cloned().collect()
}

fn has_observation(take: &Value, field: &str) -> bool {
    matches!(take.get(field), Some(Value::Map(items)) if !items.is_empty())
}

fn missing(shot: &str, field: &str) -> Value {
    warning("OBSERVATION_MISSING", shot, &format!("shot {shot} has no {field}"), &format!("record {field} on the take before comparing continuity"))
}

fn stale(shot: &str, kind: &str, name: &str, actual: &str, expected: &str, retake: &str) -> Value {
    warning(
        "STALE_TAKE",
        shot,
        &format!("shot {shot} {kind} {name} observed '{actual}' does not continue retake {retake} observed end '{expected}'"),
        &format!("chain_from {retake} so this take starts from the observed end"),
    )
}

fn closed(message: &str, retake: &str) -> Value {
    Value::Map(vec![
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("authority".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("action".into(), Value::Str("impact".into())),
        ("label".into(), Value::Str("OBSERVATION".into())),
        ("retake".into(), Value::Str(retake.into())),
        ("code".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("message".into(), Value::Str(message.into())),
        ("prep_warnings".into(), Value::List(vec![])),
    ])
}

fn refused(retake: &str, warnings: Vec<Value>, blocked: &Value) -> Value {
    Value::Map(vec![
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("authority".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("action".into(), Value::Str("impact".into())),
        ("label".into(), Value::Str("OBSERVATION".into())),
        ("retake".into(), Value::Str(retake.into())),
        ("code".into(), blocked.get("code").cloned().unwrap_or(Value::Str("NOT_COMPUTABLE".into()))),
        ("message".into(), blocked.get("message").cloned().unwrap_or(Value::Str(String::new()))),
        ("prep_warnings".into(), Value::List(warnings)),
    ])
}

fn impact(storyboard: &Value, takes: &[Value], retake: &str, overrides: &[(String, String)]) -> Value {
    let frames = frames_of(storyboard);
    let errors = prop_errors(storyboard, &frames);
    if let Some(first) = errors.first() { return closed(first, retake); }
    let Some(index) = frames.iter().enumerate().position(|(i, frame)| shot_labels(frame, i + 1).iter().any(|l| l == retake.trim())) else {
        return closed(&format!("retake {retake} is not on the storyboard"), retake);
    };
    let mut known = Vec::new();
    for (i, frame) in frames.iter().enumerate() { known.extend(shot_labels(frame, i + 1)); }
    let mut unknown: Vec<String> = overrides.iter().map(|(k, _)| k.clone()).filter(|k| !known.iter().any(|n| n == k)).collect();
    unknown.sort();
    if !unknown.is_empty() {
        let stray = warning("TAKE_NOT_FOUND", &unknown[0], &format!("--take names shot(s) not on the storyboard: {}", unknown.join(", ")), "use a frame_id or shot_id from the storyboard");
        return refused(retake, vec![stray.clone()], &stray);
    }
    let label = shot_name(&frames[index], index + 1);
    let (source, ambiguous) = select_take(&matches_take(takes, &frames[index], index + 1), &shot_labels(&frames[index], index + 1), &label, overrides);
    if let Some(ambiguous) = ambiguous { return refused(&label, vec![ambiguous.clone()], &ambiguous); }
    let Some(source) = source else { return closed(&format!("retake {retake} has no take"), retake); };
    let mut warnings = Vec::new();
    if !has_observation(&source, "observed_end_state") {
        warnings.push(missing(&label, "observed_end_state"));
    } else {
        let end_props = bucket(Some(&source), "observed_end_state", "props");
        let end_wardrobe = bucket(Some(&source), "observed_end_state", "wardrobe");
        for (later_index, frame) in frames.iter().enumerate().skip(index + 1) {
            let shot_index = later_index + 1;
            let shot = shot_name(frame, shot_index);
            let (take, ambiguous) = select_take(&matches_take(takes, frame, shot_index), &shot_labels(frame, shot_index), &shot, overrides);
            if let Some(ambiguous) = ambiguous { warnings.push(ambiguous); continue; }
            if let Some(take) = &take {
                if !has_observation(take, "observed_start_state") {
                    warnings.push(missing(&shot, "observed_start_state"));
                    continue;
                }
            }
            let observed = bucket(take.as_ref(), "observed_start_state", "props");
            for (prop_id, end_state) in &end_props {
                let actual = observed.iter().find(|(k, _)| k == prop_id).map(|(_, v)| v.clone()).or_else(|| declared_start(frame, prop_id));
                let Some(actual) = actual else { continue };
                if same_state(&states_of(storyboard, prop_id), end_state, &actual) { continue; }
                warnings.push(stale(&shot, "prop", prop_id, &actual, end_state, &label));
            }
            let wardrobe = bucket(take.as_ref(), "observed_start_state", "wardrobe");
            for (name, end_state) in &end_wardrobe {
                let Some((_, actual)) = wardrobe.iter().find(|(k, _)| k == name) else { continue };
                if actual.trim().eq_ignore_ascii_case(end_state.trim()) { continue; }
                warnings.push(stale(&shot, "wardrobe", name, actual, end_state, &label));
            }
        }
    }
    if let Some(blocked) = warnings.iter().find(|item| matches!(item.get("code").and_then(|v| v.as_str()), Some("OBSERVATION_MISSING" | "TAKE_AMBIGUOUS" | "TAKE_NOT_FOUND"))) {
        return refused(&label, warnings.clone(), blocked);
    }
    Value::Map(vec![
        ("status".into(), Value::Str("PROPOSED".into())),
        ("authority".into(), Value::Str("PROPOSED".into())),
        ("action".into(), Value::Str("impact".into())),
        ("label".into(), Value::Str("OBSERVATION".into())),
        ("retake".into(), Value::Str(label)),
        ("prep_warnings".into(), Value::List(warnings)),
    ])
}

fn load_takes(path: &str) -> Result<Vec<Value>, String> {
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

fn object_key(bill: &Value) -> Option<String> {
    for key in ["objectKey", "object_key"] {
        if let Some(Value::Str(s)) = bill.get(key) {
            if !s.trim().is_empty() { return Some(s.trim().to_string()); }
        }
    }
    None
}

fn reconcile_late_bill(entries: &[Value], bill: &Value) -> Value {
    let mut kept: Vec<Value> = entries.iter().filter(|e| e.as_map().is_some()).cloned().collect();
    let Some(key) = object_key(bill) else {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("reason".into(), Value::Str("late bill has no object key".into())),
            ("entries".into(), Value::List(kept)),
            ("appended_submit".into(), Value::Bool(false)),
        ]);
    };
    let credits = match bill.get("credits") {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    };
    let Some(credits) = credits else {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("reason".into(), Value::Str("late bill credits are missing".into())),
            ("entries".into(), Value::List(kept)),
            ("appended_submit".into(), Value::Bool(false)),
        ]);
    };
    let mut matched = false;
    for row in &mut kept {
        if !matched && row.get("kind").and_then(|v| v.as_str()) == Some("reconcile_later") && row.get("poll_object_key").and_then(|v| v.as_str()) == Some(key.as_str()) && !matches!(row.get("reconciled"), Some(Value::Bool(true))) {
            if let Value::Map(map) = row {
                map_set(map, "reconciled", Value::Bool(true));
                map_set(map, "billed_credits", if credits.fract() == 0.0 { Value::Int(credits as i64) } else { Value::Float(credits) });
            }
            matched = true;
        }
    }
    if !matched {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("reason".into(), Value::Str("no reconcile-later row for this object key".into())),
            ("entries".into(), Value::List(kept)),
            ("appended_submit".into(), Value::Bool(false)),
        ]);
    }
    kept.push(Value::Map(vec![
        ("kind".into(), Value::Str("late_bill".into())),
        ("object_key".into(), Value::Str(key)),
        ("credits".into(), if credits.fract() == 0.0 { Value::Int(credits as i64) } else { Value::Float(credits) }),
        ("submit".into(), Value::Bool(false)),
    ]));
    Value::Map(vec![
        ("status".into(), Value::Str("PROPOSED".into())),
        ("entries".into(), Value::List(kept)),
        ("appended_submit".into(), Value::Bool(false)),
    ])
}

fn help_text() -> &'static str {
    "usage: take_ledger.py [-h] [--storyboard STORYBOARD] [--plan PLAN] --takes\n                      TAKES --retake RETAKE [--take SHOT=TAKE_ID]\n                      [--output OUTPUT]\n\nPropose retake impact. Takes stay observations.\n\noptions:\n  -h, --help            show this help message and exit\n  --storyboard STORYBOARD\n  --plan PLAN\n  --takes TAKES\n  --retake RETAKE\n  --take SHOT=TAKE_ID\n  --output OUTPUT\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("usage: take_ledger.py [-h] [--storyboard STORYBOARD] [--plan PLAN] --takes\n                      TAKES --retake RETAKE [--take SHOT=TAKE_ID]\n                      [--output OUTPUT]\n");
    eprintln!("take_ledger.py: error: {message}");
    std::process::exit(2);
}

fn emit_missing(path: &str) -> ! {
    let root = skill_root();
    let script = root.join("scripts/take_ledger.py");
    let module = root.join("src/kubrick/plan/take_ledger.py");
    let loader = root.join("src/kubrick/runtime/io_safety.py");
    let probe = format!("import traceback\nfrom pathlib import Path\ntry:\n    Path({path:?}).stat()\nexcept Exception:\n    print(traceback.format_exc(), end='')\n");
    let pathlib = std::process::Command::new("python3").args(["-c", &probe]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let body = pathlib.lines().skip_while(|line| !line.contains("pathlib.py")).collect::<Vec<_>>().join("\n");
    eprint!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    runpy.run_module(\"kubrick.plan.take_ledger\", run_name=\"__main__\")\n  File \"<frozen runpy>\", line 229, in run_module\n  File \"<frozen runpy>\", line 88, in _run_code\n  File \"{}\", line 404, in <module>\n    raise SystemExit(main())\n                     ^^^^^^\n  File \"{}\", line 389, in main\n    document = load_structured(source)\n               ^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line 196, in load_structured\n    size = resolved.stat().st_size\n           ^^^^^^^^^^^^^^^\n{}\n",
        script.display(), module.display(), module.display(), loader.display(), body
    );
    std::process::exit(1);
}

fn main() {
    let argv = args();
    if flag_present(&argv, "-h") || flag_present(&argv, "--help") {
        print!("{}", help_text());
        return;
    }
    if flag_value(&argv, "--call").is_some() {
        let call = flag_value(&argv, "--call").unwrap();
        let payload = parse_json(&flag_value(&argv, "--json").unwrap_or_else(|| "{}".into())).unwrap_or(Value::Map(vec![]));
        let result = match call.as_str() {
            "impact" => {
                let takes = payload.get("takes").and_then(|v| v.as_list()).cloned().unwrap_or_default();
                let overrides = vec![];
                impact(payload.get("storyboard").unwrap_or(&Value::Map(vec![])), &takes, &payload.get_str("retake"), &overrides)
            }
            "reconcile_late_bill" => {
                let entries = payload.get("entries").and_then(|v| v.as_list()).cloned().unwrap_or_default();
                reconcile_late_bill(&entries, payload.get("bill").unwrap_or(&Value::Map(vec![])))
            }
            _ => Value::Null,
        };
        println!("{}", dumps_indent2(&result));
        return;
    }
    let mut storyboard = None;
    let mut plan = None;
    let mut takes = None;
    let mut retake = None;
    let mut take_values = Vec::new();
    let mut output = None;
    let mut i = 1;
    while i < argv.len() {
        let arg = argv[i].clone();
        if !arg.starts_with('-') { usage_error(&format!("unrecognized arguments: {arg}")); }
        let need = |i: &mut usize, name: &str| {
            *i += 1;
            if *i >= argv.len() { usage_error(&format!("argument {name}: expected one argument")); }
            argv[*i].clone()
        };
        match arg.as_str() {
            "--storyboard" => storyboard = Some(need(&mut i, "--storyboard")),
            "--plan" => plan = Some(need(&mut i, "--plan")),
            "--takes" => takes = Some(need(&mut i, "--takes")),
            "--retake" => retake = Some(need(&mut i, "--retake")),
            "--take" => take_values.push(need(&mut i, "--take")),
            "--output" => output = Some(need(&mut i, "--output")),
            other => {
                if takes.is_none() || retake.is_none() {
                    let mut missing = Vec::new();
                    if takes.is_none() { missing.push("--takes"); }
                    if retake.is_none() { missing.push("--retake"); }
                    usage_error(&format!("the following arguments are required: {}", missing.join(", ")));
                }
                usage_error(&format!("unrecognized arguments: {other}"));
            }
        }
        i += 1;
    }
    if takes.is_none() || retake.is_none() {
        let mut missing = Vec::new();
        if takes.is_none() { missing.push("--takes"); }
        if retake.is_none() { missing.push("--retake"); }
        usage_error(&format!("the following arguments are required: {}", missing.join(", ")));
    }
    let overrides = match parse_take_overrides(&take_values) {
        Ok(found) => found,
        Err(err) => { eprintln!("{err}"); std::process::exit(2); }
    };
    let source = storyboard.or(plan);
    let Some(source) = source else {
        eprintln!("impact needs --storyboard or --plan");
        std::process::exit(4);
    };
    if !Path::new(&source).is_file() { emit_missing(&source); }
    let document = load_structured(&source, None).unwrap_or_else(|err| { eprintln!("{err}"); std::process::exit(1); });
    if document.as_map().is_none() {
        eprintln!("impact storyboard must be a mapping");
        std::process::exit(4);
    }
    let loaded_takes = load_takes(&takes.unwrap()).unwrap_or_else(|err| { eprintln!("{err}"); std::process::exit(1); });
    let result = impact(&document, &loaded_takes, &retake.unwrap(), &overrides);
    if let Some(path) = output {
        write_structured_py(&path, &result).unwrap_or_else(|err| { eprintln!("{err}"); std::process::exit(1); });
    } else {
        print!("{}", pyyaml_dump(&result));
        println!();
    }
    std::process::exit(if result.get("status").and_then(|v| v.as_str()) == Some("PROPOSED") { 0 } else { 4 });
}
