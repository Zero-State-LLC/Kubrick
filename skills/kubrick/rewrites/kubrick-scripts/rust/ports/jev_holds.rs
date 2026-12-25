include!("../common.rs");

fn sibling(name: &str) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("/tmp/kubrick-rewrite-bin").join(name)
}

fn call_hold(call: &str, payload: &Value) -> Value {
    let output = std::process::Command::new(sibling("hold_scope"))
        .args(["--call", call, "--json", &dumps_sorted_compact(payload)])
        .output()
        .expect("hold_scope");
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        std::process::exit(output.status.code().unwrap_or(1));
    }
    parse_json(String::from_utf8_lossy(&output.stdout).trim()).unwrap_or(Value::Null)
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

fn hold_shot(frame: &Value, index: usize) -> String {
    match frame.get("shot_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => frame_id(frame, index),
    }
}

fn hold_labels(frame: &Value, index: usize) -> Vec<String> {
    let mut labels = vec![frame_id(frame, index), hold_shot(frame, index)];
    labels.sort();
    labels.dedup();
    labels
}

fn frames_of(document: &Value) -> Vec<Value> {
    match document.get("frames") {
        Some(Value::List(items)) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn screen_mode(frame: &Value) -> (String, Vec<String>) {
    for key in ["cast", "characters"] {
        if let Some(Value::List(items)) = frame_field(frame, key) {
            let names = items.iter().map(py_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            return (key.into(), names);
        }
    }
    ("absent".into(), vec![])
}

fn plan_scope(document: &Value) -> String {
    match call_hold("plan_scope", &Value::Map(vec![("document".into(), document.clone())])) {
        Value::Str(s) => s,
        _ => "plan".into(),
    }
}

fn shot_location(document: &Value, frame: &Value) -> String {
    match call_hold(
        "shot_location",
        &Value::Map(vec![
            ("document".into(), document.clone()),
            ("frame".into(), frame.clone()),
        ]),
    ) {
        Value::Str(s) => s,
        _ => plan_scope(document),
    }
}

fn hold_row(
    hold_id: &str,
    kind: &str,
    text: &str,
    scope: &str,
    requirement: &str,
    critical: bool,
    character: Option<&str>,
    shot: Option<&str>,
    blocked: bool,
    negative: Option<&str>,
    positive: Option<&str>,
) -> Value {
    let mut row = vec![
        ("id".into(), Value::Str(hold_id.into())),
        ("kind".into(), Value::Str(kind.into())),
        ("text".into(), Value::Str(text.into())),
        ("scope".into(), Value::Str(scope.into())),
        ("requirement".into(), Value::Str(requirement.into())),
        ("critical".into(), Value::Bool(critical)),
        ("blocked".into(), Value::Bool(blocked)),
    ];
    if let Some(character) = character {
        row.push(("character".into(), Value::Str(character.into())));
    }
    if let Some(shot) = shot {
        row.push(("shot".into(), Value::Str(shot.into())));
    }
    if let Some(negative) = negative {
        row.push(("negative".into(), Value::Str(negative.into())));
    }
    if let Some(positive) = positive {
        row.push(("positive".into(), Value::Str(positive.into())));
    }
    Value::Map(row)
}

fn text_of(item: &Value) -> Option<(String, Option<String>, Option<String>)> {
    let neg = item.get("negative").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let pos = item.get("positive").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let plain = item.get("text").or_else(|| item.get("term")).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let chosen = neg.clone().or(pos.clone()).or(plain)?;
    Some((chosen, neg, pos))
}

fn mapping_hold(item: &Value, index: usize, mut scope: String) -> Result<Value, String> {
    let parsed = text_of(item);
    let shot_id = item.get("shot").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let blocked = matches!(item.get("blocked"), Some(Value::Bool(true)));
    if parsed.is_none() && !(blocked && shot_id.is_some()) {
        return Err(format!("HOLD_LIST_INVALID hold {index} has no text"));
    }
    let (text, negative, positive) = parsed.unwrap_or((String::new(), None, None));
    let hold_id = item.get("id").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("hold-{index}"));
    let kind = item.get("kind").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "lock".into());
    let who = item.get("character").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if let Some(Value::Str(own)) = item.get("scope") {
        if !own.trim().is_empty() {
            scope = own.trim().to_string();
        }
    }
    let mut requirement = if blocked { "do_not_spend".to_string() } else { "present".to_string() };
    if !blocked {
        if let Some(Value::Str(raw)) = item.get("requirement") {
            if !raw.trim().is_empty() {
                requirement = raw.trim().to_string();
            }
        }
    }
    let critical = matches!(item.get("critical"), Some(Value::Bool(false))) == false && match item.get("critical") {
        Some(Value::Bool(v)) => *v,
        _ => true,
    };
    let text = if text.is_empty() {
        format!("shot {} is blocked", shot_id.clone().unwrap_or_default())
    } else {
        text
    };
    let built = hold_row(
        &hold_id,
        &kind,
        &text,
        &scope,
        &requirement,
        critical,
        who.as_deref(),
        shot_id.as_deref(),
        blocked,
        negative.as_deref(),
        positive.as_deref(),
    );
    Ok(call_hold(
        "annotate_hold",
        &Value::Map(vec![("item".into(), item.clone()), ("built".into(), built)]),
    ))
}

fn explicit_holds(raw: &[Value], scope: &str) -> Result<Vec<Value>, String> {
    let mut holds = Vec::new();
    for (offset, item) in raw.iter().enumerate() {
        let index = offset + 1;
        if let Value::Str(text) = item {
            if !text.trim().is_empty() {
                holds.push(hold_row(&format!("hold-{index}"), "lock", text.trim(), scope, "present", true, None, None, false, None, None));
                continue;
            }
        }
        if item.as_map().is_some() {
            holds.push(mapping_hold(item, index, scope.to_string())?);
            continue;
        }
        return Err(format!("HOLD_LIST_INVALID hold {index} is not a lock"));
    }
    Ok(holds)
}

fn hold_list(document: &Value) -> Value {
    let scope = plan_scope(document);
    if document.get("hold_list").is_some() {
        match document.get("hold_list") {
            Some(Value::List(items)) => match explicit_holds(items, &scope) {
                Ok(holds) => Value::List(holds),
                Err(err) => Value::Str(err),
            },
            _ => Value::Str("HOLD_LIST_INVALID hold_list must be a list".into()),
        }
    } else {
        let locks = match document.get("locks") {
            Some(Value::List(items)) => match explicit_holds(items, &scope) {
                Ok(holds) => holds,
                Err(err) => return Value::Str(err),
            },
            _ => vec![],
        };
        let mut holds = locks;
        if let Some(Value::Map(_)) = document.get("location") {
            if let Some(Value::List(items)) = document.get("location").and_then(|l| l.get("locks")) {
                let mut index = 0;
                for item in items {
                    let Some(text) = item.as_str() else { continue };
                    if text.trim().is_empty() { continue; }
                    index += 1;
                    holds.push(hold_row(&format!("location-{index}"), "location", text.trim(), &scope, "present", false, None, None, false, None, None));
                }
            }
        }
        if let Some(Value::Map(props)) = document.get("props") {
            for (prop_id, spec) in props {
                let Some(Value::Map(states)) = spec.get("states") else { continue };
                for (state_id, text) in states {
                    let Some(text) = text.as_str() else { continue };
                    if text.trim().is_empty() { continue; }
                    holds.push(hold_row(
                        &format!("prop-{prop_id}-{state_id}"),
                        "prop",
                        text.trim(),
                        &scope,
                        "in_scope_only",
                        false,
                        None,
                        None,
                        false,
                        None,
                        None,
                    ));
                }
            }
        }
        Value::List(holds)
    }
}

fn shots_from_document(document: &Value) -> Result<Vec<Value>, String> {
    // storyboard_prompts is not ported yet. compiled_prompts still asks that
    // Python function for the compiled shot text.
    let script = r#"
import json, sys
sys.path.insert(0, "src")
from kubrick.prompts.storyboard_prompts import shots_from_document
doc = json.load(sys.stdin)
print(json.dumps(shots_from_document(doc)))
"#;
    let mut child = std::process::Command::new("python3")
        .args(["-c", script])
        .current_dir(skill_root())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    {
        use std::io::Write;
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(dumps_indent2(document).as_bytes()).map_err(|e| e.to_string())?;
    }
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    match parse_json(String::from_utf8_lossy(&output.stdout).trim()) {
        Ok(Value::List(items)) => Ok(items),
        _ => Err("shots_from_document did not return a list".into()),
    }
}

fn compiled_prompts(document: &Value, channel: &str) -> Value {
    let frames = frames_of(document);
    if frames.is_empty() {
        return Value::List(vec![]);
    }
    let rendered = match shots_from_document(document) {
        Ok(items) => items,
        Err(err) => {
            eprint!("{err}");
            std::process::exit(1);
        }
    };
    if rendered.len() != frames.len() {
        return Value::Str("JEV_PROMPT_MISSING compiled prompt count does not match the frames".into());
    }
    let surfaces = if channel == "keyframe" {
        vec![Value::Str("image".into()), Value::Str("video".into())]
    } else {
        vec![Value::Str(channel.into())]
    };
    let mut prompts = Vec::new();
    for (offset, frame) in frames.iter().enumerate() {
        let index = offset + 1;
        let shot = &rendered[offset];
        let text = shot.get("prompt").and_then(|v| v.as_str());
        let label = hold_shot(frame, index);
        let Some(text) = text.filter(|s| !s.trim().is_empty()) else {
            return Value::Str(format!("JEV_PROMPT_MISSING shot {label} has no compiled prompt"));
        };
        let mut row = vec![
            ("shot".into(), Value::Str(label)),
            ("labels".into(), Value::List(hold_labels(frame, index).into_iter().map(Value::Str).collect())),
            ("channel".into(), Value::Str(channel.into())),
            ("surfaces".into(), Value::List(surfaces.clone())),
            ("location".into(), Value::Str(shot_location(document, frame))),
            ("prompt".into(), Value::Str(text.to_string())),
        ];
        let (mode, names) = screen_mode(frame);
        if mode != "absent" {
            row.push(("characters".into(), Value::List(names.into_iter().map(Value::Str).collect())));
        }
        if let Value::Str(view) = call_hold("frame_view", &Value::Map(vec![("frame".into(), frame.clone())])) {
            row.push(("view".into(), Value::Str(view)));
        }
        prompts.push(Value::Map(row));
    }
    Value::List(prompts)
}

fn select_prompts(prompts: &[Value], labels: &[String]) -> Value {
    if labels.is_empty() {
        return Value::List(vec![]);
    }
    let mut selected = Vec::new();
    let mut seen = Vec::new();
    for prompt in prompts {
        let Some(Value::List(names)) = prompt.get("labels") else { continue };
        let matched: Vec<String> = names.iter().map(py_str).filter(|name| labels.iter().any(|l| l == name)).collect();
        if matched.is_empty() {
            continue;
        }
        selected.push(prompt.clone());
        for name in matched {
            if !seen.iter().any(|s| s == &name) {
                seen.push(name);
            }
        }
    }
    let mut missing: Vec<String> = labels.iter().filter(|l| !seen.iter().any(|s| s == *l)).cloned().collect();
    missing.sort();
    if !missing.is_empty() {
        return Value::Str(format!("JEV_PROMPT_MISSING no compiled prompt for shot(s): {}", missing.join(", ")));
    }
    Value::List(selected)
}

fn prompts_for_cues(document: &Value, cues: &[Value]) -> Value {
    let frames = frames_of(document);
    let mut prompts = Vec::new();
    for (offset, cue) in cues.iter().enumerate() {
        let index = offset + 1;
        let Some(text) = cue.get("text").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) else {
            return Value::Str(format!("JEV_PROMPT_MISSING cue {index} has no text"));
        };
        let label = match cue.get("shot") {
            Some(shot) => py_str(shot),
            None => index.to_string(),
        };
        let frame = frames.iter().enumerate().find(|(i, frame)| {
            hold_labels(frame, i + 1).iter().any(|name| name == &label)
        }).map(|(_, frame)| frame);
        let location = if let Some(frame) = frame {
            shot_location(document, frame)
        } else {
            plan_scope(document)
        };
        prompts.push(Value::Map(vec![
            ("shot".into(), Value::Str(label.clone())),
            ("labels".into(), Value::List(vec![Value::Str(label)])),
            ("channel".into(), Value::Str("elevenlabs".into())),
            ("surfaces".into(), Value::List(vec![Value::Str("audio".into())])),
            ("location".into(), Value::Str(location)),
            ("prompt".into(), Value::Str(text.to_string())),
        ]));
    }
    Value::List(prompts)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let empty = Value::Map(vec![]);
    let document = payload.get("document").cloned().unwrap_or(empty);
    let result = match call.as_str() {
        "hold_list" => hold_list(&document),
        "compiled_prompts" => compiled_prompts(&document, payload.get("channel").and_then(|v| v.as_str()).unwrap_or("image")),
        "select_prompts" => {
            let prompts = payload.get("prompts").and_then(|v| v.as_list()).cloned().unwrap_or_default();
            let labels: Vec<String> = payload.get("labels").and_then(|v| v.as_list()).map(|items| items.iter().map(py_str).collect()).unwrap_or_default();
            select_prompts(&prompts, &labels)
        }
        "prompts_for_cues" => {
            let cues = payload.get("cues").and_then(|v| v.as_list()).cloned().unwrap_or_default();
            prompts_for_cues(&document, &cues)
        }
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
