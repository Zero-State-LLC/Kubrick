include!("../common.rs");

fn names(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(text)) => {
            let text = text.trim();
            if text.is_empty() { vec![] } else { vec![text.to_string()] }
        }
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => vec![],
    }
}

fn frame_place(frame: &Value) -> Option<String> {
    match frame.get("location") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => Some(raw.trim().to_string()),
        Some(Value::Map(_)) => {
            let raw = frame.get("location").unwrap();
            for key in ["id", "name"] {
                if let Some(Value::Str(value)) = raw.get(key) {
                    if !value.trim().is_empty() {
                        return Some(value.trim().to_string());
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn frame_view(frame: &Value) -> Option<String> {
    let views = ["front", "rear", "pov"];
    if let Some(Value::Str(raw)) = frame.get("view") {
        let name = raw.trim().to_lowercase();
        if views.contains(&name.as_str()) {
            return Some(name);
        }
    }
    if let Some(Value::Map(_)) = frame.get("camera") {
        if let Some(Value::Str(nested)) = frame.get("camera").and_then(|c| c.get("view")) {
            let name = nested.trim().to_lowercase();
            if views.contains(&name.as_str()) {
                return Some(name);
            }
        }
    }
    None
}

fn prop_in_place(prop: &Value, place: Option<&str>) -> bool {
    let Some(place) = place else { return true };
    let Some(Value::List(raw)) = prop.get("locations") else { return true };
    let found: Vec<String> = raw.iter().filter_map(|item| item.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    found.is_empty() || found.iter().any(|n| n == place)
}

fn scope(hold: &Value) -> (Vec<String>, Vec<String>, Vec<String>) {
    match hold.get("scope") {
        Some(Value::Map(_)) => {
            let raw = hold.get("scope").unwrap();
            (names(raw.get("locations")), names(raw.get("shots")), names(raw.get("characters")))
        }
        _ => (vec![], vec![], vec![]),
    }
}

fn labels(prompt: &Value) -> Vec<String> {
    let mut found = names(prompt.get("labels"));
    if let Some(Value::Str(shot)) = prompt.get("shot") {
        if !shot.trim().is_empty() && !found.iter().any(|n| n == shot.trim()) {
            found.push(shot.trim().to_string());
        }
    }
    found
}

fn lock_aspect(lock: &Value) -> &'static str {
    if let Some(Value::Str(raw)) = lock.get("aspect") {
        let aspect = raw.trim().to_lowercase();
        if aspect == "appearance" || aspect == "action" {
            return if aspect == "appearance" { "appearance" } else { "action" };
        }
    }
    if let Some(Value::Str(raw)) = lock.get("kind") {
        let kind = raw.trim().to_lowercase();
        if kind == "identity" || kind == "wardrobe" {
            return "appearance";
        }
    }
    "action"
}

fn pov_skips(lock: &Value, view: &str) -> bool {
    if view.trim().to_lowercase() != "pov" {
        return false;
    }
    let Some(Value::Str(character)) = lock.get("character") else { return false };
    if character.trim().is_empty() {
        return false;
    }
    lock_aspect(lock) == "appearance"
}

fn scoped_out(hold: &Value, location: &str, labels: &[String], characters: &[String], view: &str) -> bool {
    let (locs, shots, chars) = scope(hold);
    if !locs.is_empty() && !locs.iter().any(|n| n == location) {
        return true;
    }
    if !shots.is_empty() && !shots.iter().any(|n| labels.iter().any(|l| l == n)) {
        return true;
    }
    if !chars.is_empty() && !chars.iter().any(|n| characters.iter().any(|c| c == n)) {
        return true;
    }
    if pov_skips(hold, view) {
        return true;
    }
    let views = names(hold.get("views"));
    !views.is_empty() && !views.iter().any(|n| n == view)
}

fn place(prompt: &Value) -> String {
    match prompt.get("location") {
        Some(Value::Str(raw)) => raw.trim().to_string(),
        _ => String::new(),
    }
}

fn holds_for_prompt(holds: &Value, prompt: &Value) -> Value {
    let Value::List(items) = holds else { return Value::List(vec![]) };
    let place = place(prompt);
    if place.is_empty() && items.iter().any(|hold| !scope(hold).0.is_empty()) {
        return Value::Str("LOCATION_UNSPECIFIED a location-scoped hold needs a prompt location".into());
    }
    let view = match prompt.get("view") {
        Some(Value::Str(v)) => v.trim().to_lowercase(),
        _ => String::new(),
    };
    let characters = names(prompt.get("characters"));
    let labels = labels(prompt);
    let mut chosen = Vec::new();
    for hold in items {
        if hold.as_map().is_none() {
            continue;
        }
        if scoped_out(hold, &place, &labels, &characters, &view) {
            continue;
        }
        chosen.push(hold.clone());
    }
    Value::List(chosen)
}

fn scoped_lock_lines(holds: &Value, prompt: &Value) -> Value {
    let chosen = holds_for_prompt(holds, prompt);
    if let Value::Str(_) = chosen {
        return chosen;
    }
    let mut lines = Vec::new();
    if let Value::List(items) = chosen {
        for hold in items {
            let (locs, shots, chars) = scope(&hold);
            if locs.is_empty() && shots.is_empty() && chars.is_empty() {
                continue;
            }
            if let Some(Value::Str(text)) = hold.get("text") {
                if !text.trim().is_empty() {
                    lines.push(Value::Str(text.trim().to_string()));
                }
            }
        }
    }
    Value::List(lines)
}

fn cast_applies(hold: &Value, prompt: &Value) -> bool {
    let Some(Value::Str(character)) = hold.get("character") else { return true };
    if character.trim().is_empty() {
        return true;
    }
    let Some(Value::List(cast)) = prompt.get("characters") else { return true };
    cast.iter().any(|name| py_str(name).trim().eq_ignore_ascii_case(character.trim()))
}

fn prompt_hold_texts(holds: &Value, prompt: &Value) -> Value {
    let chosen = holds_for_prompt(holds, prompt);
    if let Value::Str(_) = chosen {
        return chosen;
    }
    let mut texts = Vec::new();
    if let Value::List(items) = chosen {
        for hold in items {
            if cast_applies(&hold, prompt) {
                if let Some(Value::Str(text)) = hold.get("text") {
                    if !text.trim().is_empty() {
                        texts.push(Value::Str(text.trim().to_string()));
                    }
                }
            }
        }
    }
    Value::List(texts)
}

fn annotate_hold(item: &Value, built: &Value) -> Value {
    let mut out = built.as_map().cloned().unwrap_or_default();
    if let Some(Value::Str(anchor)) = item.get("anchor") {
        if !anchor.trim().is_empty() {
            map_set(&mut out, "anchor", Value::Str(anchor.trim().to_string()));
        }
    }
    let views = names(item.get("views"));
    if !views.is_empty() {
        map_set(&mut out, "views", Value::List(views.into_iter().map(Value::Str).collect()));
    }
    match item.get("salience") {
        Some(Value::Int(n)) => map_set(&mut out, "salience", Value::Float(*n as f64)),
        Some(Value::Float(n)) => map_set(&mut out, "salience", Value::Float(*n)),
        _ => {}
    }
    if let Some(Value::Str(aspect)) = item.get("aspect") {
        let name = aspect.trim().to_lowercase();
        if name == "appearance" || name == "action" {
            map_set(&mut out, "aspect", Value::Str(name));
        }
    }
    if let Some(Value::Str(rear)) = item.get("rear") {
        if !rear.trim().is_empty() {
            map_set(&mut out, "rear", Value::Str(rear.trim().to_string()));
        }
    }
    if matches!(item.get("scope"), Some(Value::Map(_))) {
        let (locs, shots, chars) = scope(item);
        map_set(&mut out, "scope", Value::Map(vec![
            ("locations".into(), Value::List(locs.into_iter().map(Value::Str).collect())),
            ("shots".into(), Value::List(shots.into_iter().map(Value::Str).collect())),
            ("characters".into(), Value::List(chars.into_iter().map(Value::Str).collect())),
        ]));
    }
    Value::Map(out)
}

fn frame_id(frame: &Value, index: usize) -> String {
    match frame.get("frame_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => format!("frame-{index:03}"),
    }
}

fn frame_prompt(frame: &Value) -> Value {
    let place = frame_place(frame).unwrap_or_default();
    let view = frame_view(frame).unwrap_or_default();
    let shot = match frame.get("shot_id").or_else(|| frame.get("frame_id")) {
        Some(Value::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let mut labels = Vec::new();
    for key in ["frame_id", "shot_id"] {
        if let Some(Value::Str(s)) = frame.get(key) {
            if !s.trim().is_empty() {
                labels.push(Value::Str(s.trim().to_string()));
            }
        }
    }
    Value::Map(vec![
        ("shot".into(), Value::Str(shot)),
        ("location".into(), Value::Str(place)),
        ("view".into(), Value::Str(view)),
        ("characters".into(), Value::List(names(frame.get("characters")).into_iter().map(Value::Str).collect())),
        ("labels".into(), Value::List(labels)),
    ])
}

fn view_clauses(document: &Value, frame: &Value) -> Value {
    if frame_view(frame).as_deref() != Some("rear") {
        return Value::List(vec![]);
    }
    let Some(Value::List(raw)) = document.get("locks") else { return Value::List(vec![]) };
    let prompt = frame_prompt(frame);
    let location = prompt.get_str("location");
    let labels = names(prompt.get("labels"));
    let characters = names(prompt.get("characters"));
    let mut lines = Vec::new();
    for lock in raw {
        if lock.as_map().is_none() || scoped_out(lock, &location, &labels, &characters, "rear") {
            continue;
        }
        if let Some(Value::Str(rear)) = lock.get("rear") {
            if !rear.trim().is_empty() {
                lines.push(Value::Str(rear.trim().to_string()));
                continue;
            }
        }
        let anchor = match lock.get("anchor") {
            Some(Value::Str(a)) => a.trim().to_string(),
            _ => String::new(),
        };
        let views = names(lock.get("views"));
        if !anchor.is_empty() && (views.is_empty() || views.iter().any(|v| v == "rear")) {
            lines.push(Value::Str(format!("seen from behind there is NO visible light on the {anchor}")));
        }
    }
    Value::List(lines)
}

fn probability(value: Option<&Value>) -> Option<f64> {
    let n = match value? {
        Value::Bool(_) => return None,
        Value::Int(n) => *n as f64,
        Value::Float(n) => *n,
        _ => return None,
    };
    if n < 0.0 || n > 1.0 { None } else { Some(n) }
}

fn sample_marginal(payload: &Value) -> bool {
    let mut values = vec![payload.get("p").cloned().unwrap_or(Value::Null)];
    if let Some(Value::List(raw)) = payload.get("holds") {
        for item in raw {
            if item.as_map().is_some() {
                values.push(item.get("p").cloned().unwrap_or(Value::Null));
            }
        }
    }
    values.iter().any(|v| probability(Some(v)).map(|p| (0.4..=0.6).contains(&p)).unwrap_or(false))
}

fn choose_sample(found: &Value) -> Value {
    let Some(Value::List(samples)) = found.get("samples") else { return found.clone() };
    let mut chosen: Option<Value> = None;
    let mut count = 0;
    for item in samples {
        if item.as_map().is_none() {
            continue;
        }
        count += 1;
        if count > 3 {
            break;
        }
        chosen = Some(item.clone());
        if !sample_marginal(item) {
            return item.clone();
        }
    }
    match chosen {
        Some(item) if !sample_marginal(&item) => item,
        _ => Value::Map(vec![
            ("verdict".into(), Value::Str("fail".into())),
            ("findings".into(), Value::List(vec![Value::Map(vec![
                ("code".into(), Value::Str("JEV_MARGIN".into())),
                ("message".into(), Value::Str("p stayed between 0.4 and 0.6 after 3 samples".into())),
            ])])),
        ]),
    }
}

fn per_hold_verdict(payload: &Value) -> Value {
    let Some(Value::List(raw)) = payload.get("holds") else { return Value::Null };
    if raw.is_empty() || !raw.iter().all(|item| item.as_map().is_some() && item.get("present").is_some()) {
        return Value::Null;
    }
    let mut results = Vec::new();
    let mut findings = Vec::new();
    for item in raw {
        let Some(Value::Str(hold_id)) = item.get("hold_id") else {
            return Value::Map(vec![("error".into(), Value::Str("Jev hold verdict is incomplete".into()))]);
        };
        if hold_id.trim().is_empty() {
            return Value::Map(vec![("error".into(), Value::Str("Jev hold verdict is incomplete".into()))]);
        }
        let flags = ["present", "located", "strong"];
        if !flags.iter().all(|key| matches!(item.get(key), Some(Value::Bool(_)))) {
            return Value::Map(vec![("error".into(), Value::Str("Jev hold verdict is incomplete".into()))]);
        }
        let passed = flags.iter().all(|key| matches!(item.get(key), Some(Value::Bool(true))));
        let name = hold_id.trim().to_string();
        results.push(Value::Map(vec![
            ("hold_id".into(), Value::Str(name.clone())),
            ("present".into(), item.get("present").cloned().unwrap()),
            ("located".into(), item.get("located").cloned().unwrap()),
            ("strong".into(), item.get("strong").cloned().unwrap()),
            ("passed".into(), Value::Bool(passed)),
        ]));
        if !passed {
            findings.push(Value::Map(vec![
                ("code".into(), Value::Str("JEV_HOLD".into())),
                ("hold_id".into(), Value::Str(name.clone())),
                ("message".into(), Value::Str(format!("hold {name} failed present, located, or strong"))),
            ]));
        }
    }
    Value::Map(vec![
        ("verdict".into(), Value::Str(if findings.is_empty() { "pass".into() } else { "fail".into() })),
        ("findings".into(), Value::List(findings)),
        ("hold_results".into(), Value::List(results)),
    ])
}

fn plan_scope(document: &Value) -> String {
    match document.get("location") {
        Some(Value::Str(location)) if !location.trim().is_empty() => location.trim().to_string(),
        Some(Value::Map(_)) => {
            let location = document.get("location").unwrap();
            for key in ["id", "name"] {
                if let Some(Value::Str(value)) = location.get(key) {
                    if !value.trim().is_empty() {
                        return value.trim().to_string();
                    }
                }
            }
            if location.get("locks").map(|v| v.truthy()).unwrap_or(false) {
                "plan-location".into()
            } else {
                "plan".into()
            }
        }
        _ => "plan".into(),
    }
}

fn frames_of(document: &Value) -> Vec<Value> {
    match document.get("frames") {
        Some(Value::List(items)) => items.iter().filter(|f| f.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn hold_shot(frame: &Value, index: usize) -> String {
    match frame.get("shot_id") {
        Some(Value::Str(raw)) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => frame_id(frame, index),
    }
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
    let result = match call.as_str() {
        "frame_place" => frame_place(payload.get("frame").unwrap_or(&empty)).map(Value::Str).unwrap_or(Value::Null),
        "frame_view" => frame_view(payload.get("frame").unwrap_or(&empty)).map(Value::Str).unwrap_or(Value::Null),
        "prop_in_place" => Value::Bool(prop_in_place(payload.get("prop").unwrap_or(&empty), payload.get("place").and_then(|v| v.as_str()))),
        "holds_for_prompt" => holds_for_prompt(payload.get("holds").unwrap_or(&Value::List(vec![])), payload.get("prompt").unwrap_or(&empty)),
        "scoped_lock_lines" => scoped_lock_lines(payload.get("holds").unwrap_or(&Value::List(vec![])), payload.get("prompt").unwrap_or(&empty)),
        "prompt_hold_texts" => prompt_hold_texts(payload.get("holds").unwrap_or(&Value::List(vec![])), payload.get("prompt").unwrap_or(&empty)),
        "annotate_hold" => annotate_hold(payload.get("item").unwrap_or(&empty), payload.get("built").unwrap_or(&empty)),
        "view_clauses" => view_clauses(payload.get("document").unwrap_or(&empty), payload.get("frame").unwrap_or(&empty)),
        "sample_marginal" => Value::Bool(sample_marginal(payload.get("payload").unwrap_or(&empty))),
        "choose_sample" => choose_sample(payload.get("found").unwrap_or(&empty)),
        "per_hold_verdict" => per_hold_verdict(payload.get("payload").unwrap_or(&empty)),
        "cast_applies" => Value::Bool(cast_applies(payload.get("hold").unwrap_or(&empty), payload.get("prompt").unwrap_or(&empty))),
        "plan_scope" => Value::Str(plan_scope(payload.get("document").unwrap_or(&empty))),
        "shot_location" => Value::Str(frame_place(payload.get("frame").unwrap_or(&empty)).unwrap_or_else(|| plan_scope(payload.get("document").unwrap_or(&empty)))),
        "hold_shot" => Value::Str(hold_shot(payload.get("frame").unwrap_or(&empty), payload.get("index").and_then(|v| match v { Value::Int(n) => Some(*n as usize), _ => None }).unwrap_or(1))),
        "frame_for_hold" => {
            let document = payload.get("document").unwrap_or(&empty);
            let label = payload.get("shot").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let mut found = Value::Map(vec![]);
            for (index, frame) in frames_of(document).into_iter().enumerate() {
                let id = frame_id(&frame, index + 1);
                let shot = hold_shot(&frame, index + 1);
                if !label.is_empty() && (label == id || label == shot) {
                    found = frame;
                    break;
                }
            }
            found
        }
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
