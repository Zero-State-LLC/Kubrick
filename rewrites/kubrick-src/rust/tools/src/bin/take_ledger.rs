use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_structured, write_structured};
use kubrick_ports::retime::load_takes;
use kubrick_ports::storyboard::{frame_field, frames_of, shot_labels, shot_name, warning};
use kubrick_ports::take_select::{parse_take_overrides, select_take, unknown_override};
use kubrick_ports::value::Value;
use kubrick_ports::yaml;
use std::collections::HashMap;

fn main() {
    let args = Args::parse(&[], &["--take"]);
    let overrides = match parse_take_overrides(&args.all("--take")) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(2);
        }
    };
    let source = args.get("--storyboard").or_else(|| args.get("--plan"));
    let Some(source) = source else {
        eprintln!("impact needs --storyboard or --plan");
        std::process::exit(4);
    };
    let Some(takes_path) = args.get("--takes") else {
        eprintln!("the following arguments are required: --takes");
        std::process::exit(2);
    };
    let Some(retake) = args.get("--retake") else {
        eprintln!("the following arguments are required: --retake");
        std::process::exit(2);
    };
    let document = match load_structured(source) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(4);
        }
    };
    if !document.is_object() {
        eprintln!("impact storyboard must be a mapping");
        std::process::exit(4);
    }
    let takes = load_takes(Some(takes_path)).unwrap_or_default();
    let result = impact(&document, &takes, retake, &overrides);
    if let Some(output) = args.get("--output") {
        let _ = write_structured(output, &result);
    } else {
        print!("{}", yaml::dump(&result));
        println!();
    }
    std::process::exit(
        if result.get("status").and_then(|v| v.as_str()) == Some("PROPOSED") {
            0
        } else {
            4
        },
    );
}

fn impact(storyboard: &Value, takes: &[Value], retake: &str, overrides: &HashMap<String, String>) -> Value {
    let frames = frames_of(storyboard);
    let errors = prop_errors(storyboard, &frames);
    if !errors.is_empty() {
        return closed(&errors[0], retake);
    }
    let Some(index) = find_frame(&frames, retake) else {
        return closed(&format!("retake {} is not on the storyboard", retake), retake);
    };
    let mut known = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        known.extend(shot_labels(frame, (i + 1) as i32));
    }
    if let Some(stray) = unknown_override(overrides, &known) {
        return refused(retake, vec![stray.clone()], &stray);
    }
    let label = shot_name(&frames[index], (index + 1) as i32);
    let (source, ambiguous) = select_take(
        &matches(takes, &frames[index], (index + 1) as i32),
        &shot_labels(&frames[index], (index + 1) as i32),
        &label,
        overrides,
    );
    if let Some(ambiguous) = ambiguous {
        return refused(&label, vec![ambiguous.clone()], &ambiguous);
    }
    let Some(source) = source else {
        return closed(&format!("retake {} has no take", retake), retake);
    };
    let mut warnings = Vec::new();
    if !has_observation(&source, "observed_end_state") {
        warnings.push(missing(&label, "observed_end_state"));
    } else {
        warnings.extend(downstream(
            storyboard,
            &frames,
            takes,
            index,
            &bucket(&source, "observed_end_state", "props"),
            &bucket(&source, "observed_end_state", "wardrobe"),
            &label,
            overrides,
        ));
    }
    if let Some(blocked) = blocker(&warnings) {
        return refused(&label, warnings, &blocked);
    }
    let mut out = Value::object();
    out.set("status", Value::str("PROPOSED"));
    out.set("authority", Value::str("PROPOSED"));
    out.set("action", Value::str("impact"));
    out.set("label", Value::str("OBSERVATION"));
    out.set("retake", Value::str(label));
    out.set("prep_warnings", Value::Array(warnings));
    out
}

fn closed(message: &str, retake: &str) -> Value {
    let mut o = Value::object();
    o.set("status", Value::str("NOT_COMPUTABLE"));
    o.set("authority", Value::str("NOT_COMPUTABLE"));
    o.set("action", Value::str("impact"));
    o.set("label", Value::str("OBSERVATION"));
    o.set("retake", Value::str(retake));
    o.set("code", Value::str("NOT_COMPUTABLE"));
    o.set("message", Value::str(message));
    o.set("prep_warnings", Value::array());
    o
}

fn refused(retake: &str, warnings: Vec<Value>, blocked: &Value) -> Value {
    let mut o = Value::object();
    o.set("status", Value::str("NOT_COMPUTABLE"));
    o.set("authority", Value::str("NOT_COMPUTABLE"));
    o.set("action", Value::str("impact"));
    o.set("label", Value::str("OBSERVATION"));
    o.set("retake", Value::str(retake));
    o.set(
        "code",
        blocked
            .get("code")
            .cloned()
            .unwrap_or(Value::str("NOT_COMPUTABLE")),
    );
    o.set(
        "message",
        blocked.get("message").cloned().unwrap_or(Value::str("")),
    );
    o.set("prep_warnings", Value::Array(warnings));
    o
}

fn missing(shot: &str, field: &str) -> Value {
    warning(
        "OBSERVATION_MISSING",
        Some(shot),
        &format!("shot {} has no {}", shot, field),
        &format!("record {} on the take before comparing continuity", field),
    )
}

fn has_observation(take: &Value, field: &str) -> bool {
    matches!(take.get(field), Some(Value::Object(items)) if !items.is_empty())
}

fn blocker(items: &[Value]) -> Option<Value> {
    items.iter().find(|item| {
        matches!(
            item.get("code").and_then(|v| v.as_str()),
            Some("OBSERVATION_MISSING" | "TAKE_AMBIGUOUS" | "TAKE_NOT_FOUND")
        )
    }).cloned()
}

fn find_frame(frames: &[Value], retake: &str) -> Option<usize> {
    let token = retake.trim();
    frames.iter().enumerate().find_map(|(i, frame)| {
        if shot_labels(frame, (i + 1) as i32).iter().any(|l| l == token) {
            Some(i)
        } else {
            None
        }
    })
}

fn matches(takes: &[Value], frame: &Value, index: i32) -> Vec<Value> {
    let labels = shot_labels(frame, index);
    takes
        .iter()
        .filter(|t| {
            t.get("shot")
                .and_then(|v| v.as_str())
                .map(|s| labels.iter().any(|l| l == s.trim()))
                .unwrap_or(false)
        })
        .cloned()
        .collect()
}

fn bucket(take: &Value, key: &str, field: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(state) = take.get(key) {
        if let Some(Value::Object(raw)) = state.get(field) {
            for (k, v) in raw {
                let text = v.py_str();
                if !text.trim().is_empty() {
                    out.insert(k.clone(), text);
                }
            }
        }
    }
    out
}

fn states(document: &Value, prop_id: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(prop) = document.get("props").and_then(|p| p.get(prop_id)) {
        if let Some(Value::Object(raw)) = prop.get("states") {
            for (k, v) in raw {
                out.insert(k.clone(), v.py_str());
            }
        }
    }
    out
}

fn resolve_state(states: &HashMap<String, String>, token: &str) -> Option<String> {
    let text = token.trim();
    if states.contains_key(text) {
        return Some(text.to_string());
    }
    let folded = text.to_ascii_lowercase();
    let by_text: Vec<String> = states
        .iter()
        .filter(|(_, d)| d.to_ascii_lowercase() == folded)
        .map(|(k, _)| k.clone())
        .collect();
    if by_text.len() == 1 {
        return Some(by_text[0].clone());
    }
    let contained: Vec<String> = states
        .iter()
        .filter(|(_, d)| folded.len() >= 4 && d.to_ascii_lowercase().contains(&folded))
        .map(|(k, _)| k.clone())
        .collect();
    if contained.len() == 1 {
        return Some(contained[0].clone());
    }
    None
}

fn resolve(states: &HashMap<String, String>, token: &str) -> Option<String> {
    if let Some(found) = resolve_state(states, token) {
        return Some(found);
    }
    let folded = token.trim().to_ascii_lowercase();
    let hits: Vec<String> = states
        .keys()
        .filter(|k| folded.starts_with(&(k.to_ascii_lowercase() + " ")))
        .cloned()
        .collect();
    if hits.len() == 1 {
        Some(hits[0].clone())
    } else {
        None
    }
}

fn same(states: &HashMap<String, String>, left: &str, right: &str) -> bool {
    if left.trim().eq_ignore_ascii_case(right.trim()) {
        return true;
    }
    match (resolve(states, left), resolve(states, right)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn declared_start(frame: &Value, prop_id: &str) -> Option<String> {
    let raw = frame_field(frame, "prop_states")?;
    let value = raw.get(prop_id)?.as_str()?;
    if value.trim().is_empty() {
        return None;
    }
    if let Some((a, _)) = value.split_once("->") {
        Some(a.trim().to_string())
    } else {
        Some(value.trim().to_string())
    }
}

fn stale(shot: &str, kind: &str, name: &str, actual: &str, expected: &str, retake: &str) -> Value {
    warning(
        "STALE_TAKE",
        Some(shot),
        &format!(
            "shot {} {} {} observed '{}' does not continue retake {} observed end '{}'",
            shot, kind, name, actual, retake, expected
        ),
        &format!("chain_from {} so this take starts from the observed end", retake),
    )
}

fn downstream(
    storyboard: &Value,
    frames: &[Value],
    takes: &[Value],
    index: usize,
    end_props: &HashMap<String, String>,
    end_wardrobe: &HashMap<String, String>,
    label: &str,
    overrides: &HashMap<String, String>,
) -> Vec<Value> {
    let mut found = Vec::new();
    for later_index in (index + 1)..frames.len() {
        let frame = &frames[later_index];
        let idx = (later_index + 1) as i32;
        let shot = shot_name(frame, idx);
        let (take, ambiguous) = select_take(
            &matches(takes, frame, idx),
            &shot_labels(frame, idx),
            &shot,
            overrides,
        );
        if let Some(ambiguous) = ambiguous {
            found.push(ambiguous);
            continue;
        }
        if let Some(ref take) = take {
            if !has_observation(take, "observed_start_state") {
                found.push(missing(&shot, "observed_start_state"));
                continue;
            }
        }
        found.extend(compare_props(
            storyboard,
            frame,
            idx,
            take.as_ref(),
            end_props,
            label,
        ));
        found.extend(compare_wardrobe(frame, idx, take.as_ref(), end_wardrobe, label));
    }
    found
}

fn compare_props(
    document: &Value,
    frame: &Value,
    index: i32,
    take: Option<&Value>,
    expected: &HashMap<String, String>,
    retake: &str,
) -> Vec<Value> {
    let shot = shot_name(frame, index);
    let observed = take
        .map(|t| bucket(t, "observed_start_state", "props"))
        .unwrap_or_default();
    let mut found = Vec::new();
    for (prop_id, end_state) in expected {
        let mut actual = observed.get(prop_id).cloned();
        if actual.is_none() {
            actual = declared_start(frame, prop_id);
        }
        let Some(actual) = actual else { continue };
        if same(&states(document, prop_id), end_state, &actual) {
            continue;
        }
        found.push(stale(&shot, "prop", prop_id, &actual, end_state, retake));
    }
    found
}

fn compare_wardrobe(
    frame: &Value,
    index: i32,
    take: Option<&Value>,
    expected: &HashMap<String, String>,
    retake: &str,
) -> Vec<Value> {
    let shot = shot_name(frame, index);
    let observed = take
        .map(|t| bucket(t, "observed_start_state", "wardrobe"))
        .unwrap_or_default();
    let mut found = Vec::new();
    for (name, end_state) in expected {
        let Some(actual) = observed.get(name) else { continue };
        if actual.trim().eq_ignore_ascii_case(end_state.trim()) {
            continue;
        }
        found.push(stale(&shot, "wardrobe", name, actual, end_state, retake));
    }
    found
}

fn prop_errors(document: &Value, frames: &[Value]) -> Vec<String> {
    // Fail closed only when prop declarations are invalid; empty registry is fine.
    let Some(Value::Object(props)) = document.get("props") else {
        return Vec::new();
    };
    let mut errors = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        let shot = kubrick_ports::storyboard::frame_id(frame, (i + 1) as i32);
        if let Some(Value::Object(declared)) = frame_field(frame, "prop_states") {
            for (prop_id, raw) in declared {
                if !props.iter().any(|(k, _)| k == prop_id) {
                    continue;
                }
                if let Some(text) = raw.as_str() {
                    if text.contains("->") {
                        let parts: Vec<&str> = text.split("->").collect();
                        if parts.len() != 2 || parts[0].trim().is_empty() || parts[1].trim().is_empty()
                        {
                            errors.push(format!(
                                "prop {} on {} and {} is not reachable: declaration {:?} is invalid",
                                prop_id, shot, shot, text
                            ));
                        }
                    }
                }
            }
        }
    }
    errors
}
