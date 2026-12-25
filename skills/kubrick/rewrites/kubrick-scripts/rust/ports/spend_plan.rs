include!("../common.rs");

const CHECKLIST: [&str; 2] = [
    "on -32602 or 'Job not found', check get_movie includeCredits before any retry",
    "wait on processingJobId, not generationJobIds",
];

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

fn call_port(name: &str, call: &str, payload: &Value) -> Value {
    let output = std::process::Command::new(sibling(name))
        .args(["--call", call, "--json", &dumps_compact(payload)])
        .output();
    let Ok(output) = output else {
        eprintln!("spend_plan could not run {name}");
        std::process::exit(1);
    };
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        let _ = io::stdout().write_all(&output.stdout);
        std::process::exit(output.status.code().unwrap_or(1));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_json(text.trim()).unwrap_or(Value::Null)
}

fn dumps_compact(v: &Value) -> String {
    dumps_sorted_compact(v)
}

fn is_finite_number(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(_)) | None | Some(Value::Null) => false,
        Some(Value::Int(_)) => true,
        Some(Value::Float(n)) => n.is_finite(),
        _ => false,
    }
}

fn as_f64(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    }
}

fn whole_number(value: f64) -> Value {
    let rounded = (value * 10000.0).round() / 10000.0;
    if rounded.fract() == 0.0 && rounded.is_finite() {
        Value::Int(rounded as i64)
    } else {
        Value::Float(rounded)
    }
}

fn not_computable() -> Value {
    Value::Map(vec![
        ("label".into(), Value::Str("INFERRED".into())),
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("unit".into(), Value::Null),
        ("resolution".into(), Value::Null),
        ("rate".into(), Value::Null),
        ("shots".into(), Value::List(vec![])),
        ("total_credits".into(), Value::Null),
    ])
}

fn shot_rows(rows: &[Value]) -> Vec<(String, f64)> {
    let mut seen = Vec::new();
    let mut found = Vec::new();
    for item in rows {
        let Some(seconds) = as_f64(item.get("generated_seconds")) else { continue };
        if matches!(item.get("generated_seconds"), Some(Value::Bool(_))) {
            continue;
        }
        if let Some(Value::Str(clip)) = item.get("clip_id") {
            if !clip.trim().is_empty() {
                if seen.iter().any(|c| c == clip) {
                    continue;
                }
                seen.push(clip.clone());
            }
        }
        let label = match item.get("shot") {
            Some(Value::Str(shot)) if !shot.trim().is_empty() => shot.trim().to_string(),
            _ => "shot".into(),
        };
        found.push((label, seconds));
    }
    found
}

fn spend_estimate(provider: &str, rows: &[Value]) -> Value {
    let pricing = call_port(
        "provider_capabilities",
        "pricing_for",
        &Value::Map(vec![("provider".into(), Value::Str(provider.into()))]),
    );
    let rate = pricing.get("rate").cloned();
    if pricing.as_map().is_none() || !is_finite_number(rate.as_ref()) {
        return not_computable();
    }
    if rows.iter().any(|item| !is_finite_number(item.get("generated_seconds"))) {
        return not_computable();
    }
    let rate_n = as_f64(rate.as_ref()).unwrap_or(0.0);
    let mut shots = Vec::new();
    let mut total = 0.0;
    for (label, seconds) in shot_rows(rows) {
        let billed = call_port(
            "provider_limits",
            "billed_credits",
            &Value::Map(vec![
                ("seconds".into(), Value::Float(seconds)),
                ("rate".into(), Value::Float(rate_n)),
            ]),
        );
        let credits = as_f64(Some(&billed)).unwrap_or(f64::NAN);
        let next_total = total + credits;
        if !credits.is_finite() || !next_total.is_finite() {
            return not_computable();
        }
        total = next_total;
        shots.push(Value::Map(vec![
            ("shot".into(), Value::Str(label)),
            ("generated_seconds".into(), whole_number(seconds)),
            ("credits".into(), whole_number(credits)),
        ]));
    }
    let unit = match pricing.get("unit") {
        Some(Value::Str(s)) => Value::Str(s.clone()),
        _ => Value::Null,
    };
    let resolution = match pricing.get("resolution") {
        Some(Value::Str(s)) => Value::Str(s.clone()),
        _ => Value::Null,
    };
    Value::Map(vec![
        ("label".into(), Value::Str("INFERRED".into())),
        ("status".into(), Value::Str("INFERRED".into())),
        ("unit".into(), unit),
        ("resolution".into(), resolution),
        ("rate".into(), whole_number(rate_n)),
        ("shots".into(), Value::List(shots)),
        ("total_credits".into(), whole_number(total)),
    ])
}

fn budget_error(estimate: &Value, cap: Option<&Value>) -> Value {
    let Some(cap) = cap else { return Value::Null };
    if matches!(cap, Value::Bool(_)) || as_f64(Some(cap)).is_none() {
        return Value::Null;
    }
    let cap_n = as_f64(Some(cap)).unwrap();
    if !cap_n.is_finite() {
        return Value::Str("BUDGET_CAP_UNVERIFIABLE budget_cap_credits must be finite".into());
    }
    let cap_text = py_str(&whole_number(cap_n));
    let unverifiable = format!(
        "BUDGET_CAP_UNVERIFIABLE budget_cap_credits {cap_text} is set but the spend estimate is not computable"
    );
    if estimate.get("status").and_then(|v| v.as_str()) != Some("INFERRED") {
        return Value::Str(unverifiable);
    }
    let total = estimate.get("total_credits");
    if !is_finite_number(total) {
        return Value::Str(unverifiable);
    }
    let total_n = as_f64(total).unwrap();
    if total_n > cap_n {
        return Value::Str(format!(
            "BUDGET_CAP_EXCEEDED estimate {} credits is above budget_cap_credits {cap_text}",
            py_str(&whole_number(total_n))
        ));
    }
    Value::Null
}

fn capabilities(provider: &str, document: Option<&Value>) -> Value {
    let mut payload = vec![("provider".into(), Value::Str(provider.into()))];
    if let Some(document) = document {
        payload.push(("document".into(), document.clone()));
    }
    call_port("provider_capabilities", "capabilities_for_document", &Value::Map(payload))
}

fn shot_count_warning(count: i64, provider: &str, document: Option<&Value>) -> Value {
    let caps = capabilities(provider, document);
    let multi = matches!(caps.get("is_multi_shot_single_clip"), Some(Value::Bool(true)));
    if !multi || count <= 5 {
        return Value::Null;
    }
    Value::Map(vec![
        ("code".into(), Value::Str("SHOT_COUNT_HIGH".into())),
        ("shot".into(), Value::Null),
        ("message".into(), Value::Str(format!("{count} shots in one clip is above 5"))),
        ("recommendation".into(), Value::Str("split the clip so each generation has at most 5 shots".into())),
    ])
}

fn split_clauses(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ';' {
            let piece = current.trim().to_string();
            if !piece.is_empty() {
                parts.push(piece);
            }
            current.clear();
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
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

fn dedupe_clauses(clauses: &[String]) -> Vec<String> {
    let mut seen = Vec::new();
    let mut ordered = Vec::new();
    for clause in clauses {
        for part in split_clauses(clause) {
            let key = part.to_lowercase();
            if seen.iter().any(|s| s == &key) {
                continue;
            }
            seen.push(key);
            ordered.push(part);
        }
    }
    ordered
}

fn stripped_lock(negative: &str) -> (String, bool) {
    let raw = negative.trim();
    let lower = raw.to_lowercase();
    for prefix in ["character-lock", "identity-lock", "identity"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let trimmed = rest.trim_start();
            if trimmed.strip_prefix(':').is_some() {
                let idx = raw.to_lowercase().find(':').unwrap_or(0);
                let text = raw[idx + 1..].trim_start().to_string();
                return (text, true);
            }
        }
    }
    (raw.to_string(), false)
}

fn feature_pair(feature: &str) -> Option<(&'static str, &'static str)> {
    Some(match feature {
        "nose" => ("smooth featureless skin where a nose would be", "the locked character's face has no nose"),
        "eye" => ("smooth uninterrupted skin where an eye would be", "the locked character's face has no eye"),
        "eyes" => ("smooth uninterrupted skin where eyes would be", "the locked character's face has no eyes"),
        "mouth" => ("smooth uninterrupted skin where a mouth would be", "the locked character's face has no mouth"),
        "ear" => ("smooth uninterrupted skin where an ear would be", "the locked character's head has no ear"),
        "ears" => ("smooth uninterrupted skin where ears would be", "the locked character's head has no ears"),
        "hair" => ("a hairless scalp", "the locked character has no hair"),
        "lip" => ("smooth skin where a lip would be", "the locked character's face has no lip"),
        "lips" => ("smooth skin where lips would be", "the locked character's face has no lips"),
        "teeth" => ("a closed featureless mouth line", "the locked character's face has no teeth"),
        "eyebrow" => ("smooth skin where an eyebrow would be", "the locked character's face has no eyebrow"),
        "eyebrows" => ("smooth skin where eyebrows would be", "the locked character's face has no eyebrows"),
        _ => return None,
    })
}

fn no_prefix(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    for prefix in ["no", "without"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.starts_with(|c: char| c.is_whitespace()) {
                let taken = text.len() - rest.trim_start().len();
                return Some(text[taken..].trim().to_string());
            }
        }
    }
    None
}

fn character_lock_feature(negative: &str, from_lock: bool) -> Option<String> {
    let (text, prefixed) = stripped_lock(negative);
    let explicit = from_lock || prefixed;
    let key = no_prefix(&text)?.trim().to_lowercase();
    if feature_pair(&key).is_some() {
        return Some(key);
    }
    let first = key.split(' ').next().unwrap_or("");
    if feature_pair(first).is_some() {
        return Some(first.to_string());
    }
    if !explicit || key.is_empty() {
        return None;
    }
    Some(key)
}

fn character_lock_positive(negative: &str, from_lock: bool) -> Option<Vec<String>> {
    let (text, prefixed) = stripped_lock(negative);
    let explicit = from_lock || prefixed;
    if no_prefix(&text).is_none() {
        if explicit && !text.is_empty() && !text.trim().is_empty() {
            return Some(vec![text]);
        }
        return None;
    }
    let feature = character_lock_feature(negative, from_lock)?;
    if let Some((present, absent)) = feature_pair(&feature) {
        return Some(vec![present.into(), absent.into()]);
    }
    Some(vec![format!(
        "the locked character has no {feature}; the {feature} stays absent in every frame"
    )])
}

fn character_lock_clauses(negatives: &[Value], from_lock: bool) -> Vec<String> {
    let mut clauses = Vec::new();
    for negative in negatives {
        if let Some(found) = character_lock_positive(&py_str(negative), from_lock) {
            clauses.extend(found);
        }
    }
    dedupe_clauses(&clauses)
}

fn as_list(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.clone(),
        _ => vec![],
    }
}

fn identity_pool(document: &Value) -> Vec<String> {
    let mut locks = Vec::new();
    locks.extend(as_list(document.get("character_locks")));
    if let Some(Value::Map(chars)) = document.get("characters") {
        for (_, spec) in chars {
            if spec.as_map().is_some() {
                locks.extend(as_list(spec.get("character_locks")));
            }
        }
    }
    character_lock_clauses(&locks, true)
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

fn is_wardrobe(clause: &str) -> bool {
    clause.starts_with("WARDROBE LOCK:")
}

fn is_prop(clause: &str) -> bool {
    clause.contains(" LOCK:") && !is_wardrobe(clause)
}

fn is_identity(clause: &str, known: &[String]) -> bool {
    let folded = clause.to_lowercase();
    known.iter().any(|item| item == &folded) || folded.contains("never swap sides")
}

fn lock_line(clause: &str, known: &[String]) -> bool {
    is_wardrobe(clause) || is_prop(clause) || is_identity(clause, known)
}

fn continuity(frames: &[Value], document: &Value) -> Vec<String> {
    let known: Vec<String> = identity_pool(document).into_iter().map(|s| s.to_lowercase()).collect();
    let assigned = call_port(
        "continuity_locks",
        "prop_assignments",
        &Value::Map(vec![
            ("document".into(), document.clone()),
            ("frames".into(), Value::List(frames.to_vec())),
        ]),
    );
    let lines_map = assigned.as_list().and_then(|items| items.first()).cloned().unwrap_or(Value::Map(vec![]));
    let mut ordered = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        let shot = frame_id(frame, index + 1);
        let props: Vec<String> = lines_map
            .get(&shot)
            .and_then(|v| v.as_list())
            .map(|items| items.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let prompt = call_port(
            "reference_lint",
            "prompt_lines",
            &Value::Map(vec![
                ("document".into(), document.clone()),
                ("frame".into(), frame.clone()),
                ("prop_lines".into(), Value::List(props.into_iter().map(Value::Str).collect())),
            ]),
        );
        if let Some(items) = prompt.as_list() {
            for clause in items {
                let text = clause.as_str().unwrap_or("").to_string();
                if lock_line(&text, &known) && !ordered.iter().any(|c| c == &text) {
                    ordered.push(text);
                }
            }
        }
    }
    for clause in identity_pool(document) {
        if !ordered.iter().any(|c| c == &clause) {
            ordered.push(clause);
        }
    }
    ordered
}

fn lighting(frames: &[Value]) -> String {
    let mut seen = Vec::new();
    for frame in frames {
        let Some(Value::Map(states)) = frame_field(frame, "light_states") else { continue };
        for (_, value) in states {
            let text = py_str(value).trim().to_string();
            if !text.is_empty() && !seen.iter().any(|s| s == &text) {
                seen.push(text);
            }
        }
    }
    if seen.is_empty() { "unspecified".into() } else { seen.join("; ") }
}

fn ending(frame: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(Value::Str(action)) = frame_field(frame, "action") {
        if !action.trim().is_empty() {
            parts.push(action.trim().to_string());
        }
    }
    if let Some(Value::Map(states)) = frame_field(frame, "object_states") {
        for (_, value) in states {
            let text = py_str(value).trim().to_string();
            if !text.is_empty() && !parts.iter().any(|s| s == &text) {
                parts.push(text);
            }
        }
    }
    if parts.is_empty() { "unspecified".into() } else { parts.join("; ") }
}

fn multi_shot_prompt(provider: &str, frames: &[Value], directives: &[Value], document: &Value, aspect: &str) -> Value {
    let caps = capabilities(provider, Some(document));
    if !matches!(caps.get("is_multi_shot_single_clip"), Some(Value::Bool(true))) || frames.is_empty() {
        return Value::Null;
    }
    let rows = shot_rows(directives);
    let total = whole_number(rows.iter().map(|(_, seconds)| seconds).sum());
    let ratio = if aspect.trim().is_empty() { "unspecified" } else { aspect.trim() };
    let mut lines = vec![format!(
        "{} shots, {}s generated, aspect {ratio}, lighting: {}",
        frames.len(),
        py_str(&total),
        lighting(frames)
    )];
    for (index, frame) in frames.iter().enumerate() {
        let prompt = frame.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        let seconds = rows.get(index).map(|(_, s)| *s).unwrap_or(0.0);
        lines.push(format!("Shot {} ({}s): {prompt}", index + 1, py_str(&whole_number(seconds))));
    }
    lines.push("Continuity:".into());
    lines.extend(continuity(frames, document));
    lines.push(format!("Ending state: {}", ending(frames.last().unwrap())));
    Value::Str(lines.join("\n"))
}

fn stamp_closed(payload: &Value, message: &str, extra: &Value) -> Value {
    let mut out = payload.clone();
    if message.starts_with("BUDGET_CAP_EXCEEDED") || message.starts_with("BUDGET_CAP_UNVERIFIABLE") {
        if let Value::Map(map) = &mut out {
            map_set(map, "code", Value::Str(message.split_whitespace().next().unwrap_or("").into()));
            if let Some(items) = extra.as_map() {
                for (k, v) in items {
                    map_set(map, k, v.clone());
                }
            }
        }
    } else if message.starts_with("VOICE_LOCK_VIOLATION") {
        if let Value::Map(map) = &mut out {
            map_set(map, "code", Value::Str("VOICE_LOCK_VIOLATION".into()));
        }
    }
    out
}

fn keyframe_extras(document: &Value, frames: &[Value], directives: &[Value], aspect: &str) -> Value {
    let estimate = spend_estimate("keyframe", directives);
    let mut extra = vec![
        ("spend_estimate".into(), estimate.clone()),
        ("execution_checklist".into(), Value::List(CHECKLIST.iter().map(|s| Value::Str((*s).into())).collect())),
    ];
    let prompt = multi_shot_prompt("keyframe", frames, directives, document, aspect);
    if prompt.truthy() {
        extra.push(("multi_shot_prompt".into(), prompt));
    }
    let err = budget_error(&estimate, document.get("budget_cap_credits"));
    Value::List(vec![Value::Map(extra), err])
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
    let document = payload.get("document").cloned().unwrap_or(empty.clone());
    let frames = payload.get("frames").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let rows = payload.get("rows").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let provider = payload.get("provider").and_then(|v| v.as_str()).unwrap_or("generic");
    let result = match call.as_str() {
        "spend_estimate" => spend_estimate(provider, &rows),
        "budget_error" => budget_error(payload.get("estimate").unwrap_or(&empty), payload.get("cap")),
        "shot_count_warning" => shot_count_warning(
            match payload.get("count") { Some(Value::Int(n)) => *n, _ => 0 },
            provider,
            payload.get("document"),
        ),
        "multi_shot_prompt" => multi_shot_prompt(
            provider,
            &frames,
            &rows,
            &document,
            payload.get("aspect").and_then(|v| v.as_str()).unwrap_or(""),
        ),
        "keyframe_extras" => keyframe_extras(
            &document,
            &frames,
            &rows,
            payload.get("aspect").and_then(|v| v.as_str()).unwrap_or(""),
        ),
        "stamp_closed" => stamp_closed(
            payload.get("payload").unwrap_or(&empty),
            payload.get("message").and_then(|v| v.as_str()).unwrap_or(""),
            payload.get("extra").unwrap_or(&empty),
        ),
        "whole_number" => whole_number(as_f64(payload.get("value")).unwrap_or(0.0)),
        "attach_spend" => {
            let mut result = payload.get("result").cloned().unwrap_or(empty);
            if let Value::Map(map) = &mut result {
                map_set(map, "spend_estimate", spend_estimate(provider, &rows));
                map_set(map, "execution_checklist", Value::List(CHECKLIST.iter().map(|s| Value::Str((*s).into())).collect()));
            }
            result
        }
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
