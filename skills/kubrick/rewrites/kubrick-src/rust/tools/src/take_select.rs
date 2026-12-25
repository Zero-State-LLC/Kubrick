use crate::storyboard::warning;
use crate::value::Value;
use std::collections::HashMap;

pub fn parse_take_overrides(values: &[String]) -> Result<HashMap<String, String>, String> {
    let mut found = HashMap::new();
    for value in values {
        let (shot, wanted) = match value.split_once('=') {
            Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
            None => {
                return Err(format!(
                    "--take expects <shot>=<take_id>, got {}",
                    py_repr(value)
                ))
            }
        };
        if shot.is_empty() || wanted.is_empty() {
            return Err(format!(
                "--take expects <shot>=<take_id>, got {}",
                py_repr(value)
            ));
        }
        if let Some(prev) = found.get(&shot) {
            if prev != &wanted {
                return Err(format!(
                    "--take gives shot {} two takes: {}, {}",
                    shot, prev, wanted
                ));
            }
        }
        found.insert(shot, wanted);
    }
    Ok(found)
}

fn py_repr(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

pub fn unknown_override(overrides: &HashMap<String, String>, known: &[String]) -> Option<Value> {
    let mut unknown: Vec<String> = overrides
        .keys()
        .filter(|k| !known.iter().any(|x| x == *k))
        .cloned()
        .collect();
    unknown.sort();
    if unknown.is_empty() {
        return None;
    }
    Some(warning(
        "TAKE_NOT_FOUND",
        Some(&unknown[0]),
        &format!(
            "--take names shot(s) not on the storyboard: {}",
            unknown.join(", ")
        ),
        "use a frame_id or shot_id from the storyboard",
    ))
}

pub fn take_id(take: &Value) -> Option<String> {
    take.get("take_id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn select_take(
    matches: &[Value],
    labels: &[String],
    shot: &str,
    overrides: &HashMap<String, String>,
) -> (Option<Value>, Option<Value>) {
    let mut sorted = labels.to_vec();
    sorted.sort();
    for label in &sorted {
        if let Some(wanted) = overrides.get(label) {
            for take in matches {
                if take_id(take).as_deref() == Some(wanted.as_str()) {
                    return (Some(take.clone()), None);
                }
            }
            return (
                None,
                Some(warning(
                    "TAKE_NOT_FOUND",
                    Some(shot),
                    &format!("shot {} has no take {}", shot, wanted),
                    "check --take against take_id values in takes.yaml",
                )),
            );
        }
    }
    let selected: Vec<Value> = matches
        .iter()
        .filter(|t| t.get("selected").and_then(|v| v.as_bool()) == Some(true))
        .cloned()
        .collect();
    if selected.len() > 1 {
        return (
            None,
            Some(warning(
                "TAKE_AMBIGUOUS",
                Some(shot),
                &format!("shot {} has {} takes marked selected", shot, selected.len()),
                "set selected true on exactly one take for this shot",
            )),
        );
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
    (
        None,
        Some(warning(
            "TAKE_AMBIGUOUS",
            Some(shot),
            &format!("shot {} has several takes and none is selected", shot),
            "set selected true on exactly one take for this shot",
        )),
    )
}
