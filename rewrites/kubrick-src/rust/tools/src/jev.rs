use crate::json;
use crate::sha256;
use crate::timeutil::utc_timestamp;
use crate::value::Value;

pub fn override_requested(flag: bool) -> (bool, String) {
    if flag {
        return (true, "flag".into());
    }
    let raw = std::env::var("KUBRICK_JEV_OVERRIDE")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if ["1", "true", "yes"].contains(&raw.as_str()) {
        (true, "env".into())
    } else {
        (false, String::new())
    }
}

fn result(
    status: &str,
    authority: &str,
    code: &str,
    blocks: bool,
    message: &str,
    holds: &[Value],
    checks: &[Value],
    override_: bool,
    override_logged: bool,
    override_source: &str,
) -> Value {
    let mut r = Value::object();
    r.set("status", Value::str(status));
    r.set("authority", Value::str(authority));
    r.set("code", Value::str(code));
    r.set("blocks_spend", Value::Bool(blocks));
    r.set("checked_before_spend", Value::Bool(true));
    r.set("override", Value::Bool(override_));
    r.set("override_logged", Value::Bool(override_logged));
    r.set(
        "override_source",
        if override_source.is_empty() {
            Value::Null
        } else {
            Value::str(override_source)
        },
    );
    r.set(
        "hold_ids",
        Value::Array(
            holds
                .iter()
                .filter_map(|h| h.get("id").cloned())
                .filter(|v| !v.is_null())
                .map(|v| Value::str(v.py_str()))
                .collect(),
        ),
    );
    r.set("checks", Value::Array(checks.to_vec()));
    r.set("message", Value::str(message));
    r.set("checked_at", Value::str(utc_timestamp()));
    r
}

pub fn hold_list(document: &Value) -> Result<Vec<Value>, String> {
    if document.has("hold_list") {
        match document.get("hold_list") {
            Some(Value::Array(items)) => explicit_holds(items),
            _ => Err("HOLD_LIST_INVALID hold_list must be a list".into()),
        }
    } else {
        let mut holds = plan_locks(document.get("locks"))?;
        holds.extend(location_holds(document));
        holds.extend(prop_holds(document));
        Ok(holds)
    }
}

fn explicit_holds(raw: &[Value]) -> Result<Vec<Value>, String> {
    let mut holds = Vec::new();
    for (i, item) in raw.iter().enumerate() {
        let index = i + 1;
        if let Some(s) = item.as_str() {
            if !s.trim().is_empty() {
                holds.push(hold(
                    &format!("hold-{}", index),
                    "lock",
                    s.trim(),
                    "present",
                    true,
                    false,
                    None,
                    None,
                ));
                continue;
            }
        }
        if item.is_object() {
            holds.push(mapping_hold(item, index)?);
            continue;
        }
        return Err(format!("HOLD_LIST_INVALID hold {} is not a lock", index));
    }
    Ok(holds)
}

fn mapping_hold(item: &Value, index: usize) -> Result<Value, String> {
    let negative = item
        .get("negative")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let positive = item
        .get("positive")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let plain = item
        .get("text")
        .or_else(|| item.get("term"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let chosen = negative.clone().or(positive.clone()).or(plain);
    let shot = item
        .get("shot")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let blocked = item.get("blocked").and_then(|v| v.as_bool()) == Some(true);
    if chosen.is_none() && !(blocked && shot.is_some()) {
        return Err(format!("HOLD_LIST_INVALID hold {} has no text", index));
    }
    let text = chosen.unwrap_or_else(|| format!("shot {} is blocked", shot.clone().unwrap_or_default()));
    let hold_id = item
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("hold-{}", index));
    let kind = item
        .get("kind")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "lock".into());
    let mut requirement = if blocked { "do_not_spend" } else { "present" }.to_string();
    if !blocked {
        if let Some(r) = item.get("requirement").and_then(|v| v.as_str()) {
            if !r.trim().is_empty() {
                requirement = r.trim().to_string();
            }
        }
    }
    let critical = item.get("critical").and_then(|v| v.as_bool()).unwrap_or(true);
    Ok(hold(
        &hold_id,
        &kind,
        &text,
        &requirement,
        critical,
        blocked,
        shot.as_deref(),
        negative.as_deref().or(positive.as_deref()),
    ))
}

fn hold(
    hold_id: &str,
    kind: &str,
    text: &str,
    requirement: &str,
    critical: bool,
    blocked: bool,
    shot: Option<&str>,
    _line: Option<&str>,
) -> Value {
    let mut found = Value::object();
    found.set("id", Value::str(hold_id));
    found.set("kind", Value::str(kind));
    found.set("text", Value::str(text));
    found.set("scope", Value::str(""));
    found.set("requirement", Value::str(requirement));
    found.set("critical", Value::Bool(critical));
    found.set("blocked", Value::Bool(blocked));
    if let Some(s) = shot {
        found.set("shot", Value::str(s));
    }
    found
}

fn plan_locks(raw: Option<&Value>) -> Result<Vec<Value>, String> {
    match raw {
        Some(Value::Array(items)) => explicit_holds(items),
        _ => Ok(Vec::new()),
    }
}

fn location_holds(document: &Value) -> Vec<Value> {
    let Some(location) = document.get("location") else {
        return Vec::new();
    };
    let Some(Value::Array(raw)) = location.get("locks") else {
        return Vec::new();
    };
    let mut holds = Vec::new();
    let mut index = 0;
    for item in raw {
        if let Some(s) = item.as_str() {
            if s.trim().is_empty() {
                continue;
            }
            index += 1;
            holds.push(hold(
                &format!("location-{}", index),
                "location",
                s.trim(),
                "present",
                false,
                false,
                None,
                None,
            ));
        }
    }
    holds
}

fn prop_holds(document: &Value) -> Vec<Value> {
    let Some(Value::Object(props)) = document.get("props") else {
        return Vec::new();
    };
    let mut holds = Vec::new();
    for (prop_id, spec) in props {
        let Some(Value::Object(states)) = spec.get("states") else {
            continue;
        };
        for (state_id, text) in states {
            if let Some(s) = text.as_str() {
                if s.trim().is_empty() {
                    continue;
                }
                holds.push(hold(
                    &format!("prop-{}-{}", prop_id, state_id),
                    "prop",
                    s.trim(),
                    "in_scope_only",
                    false,
                    false,
                    None,
                    None,
                ));
            }
        }
    }
    holds
}

pub fn prompts_for_cues(document: &Value, cues: &[Value]) -> Result<Vec<Value>, String> {
    let mut prompts = Vec::new();
    for (i, cue) in cues.iter().enumerate() {
        let index = i + 1;
        let text = cue.get("text").and_then(|v| v.as_str()).unwrap_or("");
        if text.trim().is_empty() {
            return Err(format!("JEV_PROMPT_MISSING cue {} has no text", index));
        }
        let shot = cue.get("shot");
        let label = shot
            .map(|v| v.py_str())
            .unwrap_or_else(|| index.to_string());
        let mut row = Value::object();
        row.set("shot", Value::str(&label));
        row.set("labels", Value::Array(vec![Value::str(&label)]));
        row.set("channel", Value::str("elevenlabs"));
        row.set("surfaces", Value::Array(vec![Value::str("audio")]));
        row.set("location", Value::str(""));
        row.set("prompt", Value::str(text));
        prompts.push(row);
        let _ = document;
    }
    Ok(prompts)
}

pub fn compiled_prompts(document: &Value, channel: &str) -> Result<Vec<Value>, String> {
    let frames = crate::storyboard::frames_of(document);
    if frames.is_empty() {
        return Ok(Vec::new());
    }
    // Without the full prompt compiler, use frame prompt/action text when present.
    let mut prompts = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        let index = (i + 1) as i32;
        let text = frame
            .get("prompt")
            .or_else(|| frame.get("action"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let label = crate::storyboard::shot_name(frame, index);
        let text = if text.trim().is_empty() {
            "evidenced frame state".to_string()
        } else {
            text
        };
        let mut labels = crate::storyboard::shot_labels(frame, index);
        labels.sort();
        let surfaces = if channel == "keyframe" {
            vec![Value::str("image"), Value::str("video")]
        } else {
            vec![Value::str(channel)]
        };
        let mut row = Value::object();
        row.set("shot", Value::str(&label));
        row.set(
            "labels",
            Value::Array(labels.into_iter().map(Value::str).collect()),
        );
        row.set("channel", Value::str(channel));
        row.set("surfaces", Value::Array(surfaces));
        row.set("location", Value::str(""));
        row.set("prompt", Value::str(text));
        prompts.push(row);
    }
    Ok(prompts)
}

pub fn select_prompts(prompts: &[Value], labels: &[String]) -> Result<Vec<Value>, String> {
    if labels.is_empty() {
        return Ok(Vec::new());
    }
    let mut selected = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for prompt in prompts {
        let names: Vec<String> = prompt
            .get("labels")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().map(|x| x.py_str()).collect())
            .unwrap_or_default();
        let matched: Vec<String> = labels
            .iter()
            .filter(|l| names.iter().any(|n| n == *l))
            .cloned()
            .collect();
        if matched.is_empty() {
            continue;
        }
        selected.push(prompt.clone());
        seen.extend(matched);
    }
    let missing: Vec<String> = labels
        .iter()
        .filter(|l| !seen.contains(*l))
        .cloned()
        .collect();
    if !missing.is_empty() {
        let mut m = missing;
        m.sort();
        return Err(format!(
            "JEV_PROMPT_MISSING no compiled prompt for shot(s): {}",
            m.join(", ")
        ));
    }
    Ok(selected)
}

fn blocked_ids(holds: &[Value]) -> Vec<String> {
    holds
        .iter()
        .filter(|h| h.get("blocked").and_then(|v| v.as_bool()) == Some(true))
        .filter_map(|h| h.get("shot").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .collect()
}

fn prompt_labels(prompt: &Value) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(s) = prompt.get("shot").and_then(|v| v.as_str()) {
        if !s.trim().is_empty() {
            names.push(s.trim().to_string());
        }
    }
    if let Some(Value::Array(raw)) = prompt.get("labels") {
        for item in raw {
            if let Some(s) = item.as_str() {
                if !s.trim().is_empty() {
                    names.push(s.trim().to_string());
                }
            }
        }
    }
    names
}

pub fn prompt_sha256(text: &str) -> String {
    sha256::sha256_hex(text.as_bytes())
}

fn load_recorded(path: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    json::parse(&text)
}

pub fn check_before_spend(
    holds: Result<Vec<Value>, String>,
    prompts: &[Value],
    override_: bool,
    override_source: &str,
    verdicts_path: Option<&str>,
) -> Value {
    let holds = match holds {
        Ok(h) => h,
        Err(msg) => {
            let code = msg.split_whitespace().next().unwrap_or("HOLD_LIST_INVALID");
            return result(
                "BLOCKED",
                "NOT_COMPUTABLE",
                code,
                true,
                &msg,
                &[],
                &[],
                false,
                false,
                "",
            );
        }
    };
    if holds.is_empty() || prompts.is_empty() {
        let code = if holds.is_empty() { "NO_HOLDS" } else { "NO_SPEND" };
        return result(
            "PASS",
            "PROPOSED",
            code,
            false,
            "no hold check was required before this step",
            &holds,
            &[],
            false,
            false,
            "",
        );
    }
    let blocked = blocked_ids(&holds);
    let mut local = Vec::new();
    for prompt in prompts {
        let labels = prompt_labels(prompt);
        let matched: Vec<String> = labels
            .iter()
            .filter(|l| blocked.iter().any(|b| b == *l))
            .cloned()
            .collect();
        if matched.is_empty() {
            continue;
        }
        let mut m = matched;
        m.sort();
        let shot = prompt
            .get("shot")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| m[0].clone());
        let mut finding = Value::object();
        finding.set("code", Value::str("BLOCKED_SHOT"));
        finding.set("hold_id", Value::str(&m[0]));
        finding.set(
            "message",
            Value::str(format!("shot {} is on the hold list", m[0])),
        );
        let mut check = Value::object();
        check.set("shot", Value::str(shot));
        check.set(
            "channel",
            prompt.get("channel").cloned().unwrap_or(Value::Null),
        );
        check.set(
            "prompt_sha256",
            Value::str(prompt_sha256(
                prompt.get("prompt").and_then(|v| v.as_str()).unwrap_or(""),
            )),
        );
        check.set("verdict", Value::str("fail"));
        check.set("findings", Value::Array(vec![finding]));
        local.push(check);
    }
    let recorded = verdicts_path
        .map(|p| p.to_string())
        .or_else(|| {
            std::env::var("KUBRICK_JEV_VERDICTS")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });
    if recorded.is_none() && std::env::var("KUBRICK_JEV_URL").ok().filter(|s| !s.trim().is_empty()).is_none()
    {
        if !local.is_empty() {
            return blocked_hold(&holds, &local, override_, override_source);
        }
        return unreachable(
            &holds,
            "Jev is not configured",
            override_,
            override_source,
        );
    }
    let table = if let Some(path) = recorded {
        match load_recorded(&path) {
            Ok(v) => v,
            Err(e) => {
                if !local.is_empty() {
                    return blocked_hold(&holds, &local, override_, override_source);
                }
                return unreachable(&holds, &e, override_, override_source);
            }
        }
    } else {
        if !local.is_empty() {
            return blocked_hold(&holds, &local, override_, override_source);
        }
        return unreachable(
            &holds,
            "live Jev was not compared",
            override_,
            override_source,
        );
    };
    let mut checks = local;
    for prompt in prompts {
        let labels = prompt_labels(prompt);
        if labels.iter().any(|l| blocked.iter().any(|b| b == l)) {
            continue;
        }
        let key = verdict_key(prompt, &holds);
        let verdict = table
            .get("verdicts")
            .and_then(|v| v.get(&key))
            .cloned()
            .or_else(|| table.get(&key).cloned());
        let Some(verdict) = verdict else {
            return unreachable(
                &holds,
                "no recorded verdict for this prompt",
                override_,
                override_source,
            );
        };
        let mut check = Value::object();
        check.set(
            "shot",
            prompt.get("shot").cloned().unwrap_or(Value::Null),
        );
        check.set(
            "channel",
            prompt.get("channel").cloned().unwrap_or(Value::Null),
        );
        check.set(
            "location",
            prompt.get("location").cloned().unwrap_or(Value::Null),
        );
        check.set(
            "prompt_sha256",
            Value::str(prompt_sha256(
                prompt.get("prompt").and_then(|v| v.as_str()).unwrap_or(""),
            )),
        );
        check.set(
            "verdict",
            verdict.get("verdict").cloned().unwrap_or(Value::str("fail")),
        );
        check.set(
            "findings",
            verdict
                .get("findings")
                .cloned()
                .unwrap_or_else(Value::array),
        );
        checks.push(check);
    }
    let failed: Vec<Value> = checks
        .iter()
        .filter(|c| c.get("verdict").and_then(|v| v.as_str()) == Some("fail"))
        .cloned()
        .collect();
    if !failed.is_empty() {
        return blocked_hold(&holds, &failed, override_, override_source);
    }
    result(
        "PASS",
        "PROPOSED",
        "CLEAR",
        false,
        "Jev passed every prompt against the hold list",
        &holds,
        &checks,
        false,
        false,
        "",
    )
}

fn verdict_key(prompt: &Value, holds: &[Value]) -> String {
    let mut body = Value::object();
    let mut judged = Value::object();
    judged.set("shot", prompt.get("shot").cloned().unwrap_or(Value::Null));
    judged.set(
        "prompt",
        prompt.get("prompt").cloned().unwrap_or(Value::str("")),
    );
    body.set("prompt", judged);
    body.set("holds", Value::Array(holds.to_vec()));
    sha256::sha256_hex(json::dumps_canonical_unicode(&body).as_bytes())
}

fn blocked_hold(holds: &[Value], checks: &[Value], override_: bool, override_source: &str) -> Value {
    let mut parts = Vec::new();
    for check in checks {
        if let Some(Value::Array(findings)) = check.get("findings") {
            for finding in findings {
                let code = finding.get("code").and_then(|v| v.as_str()).unwrap_or("");
                let message = finding.get("message").and_then(|v| v.as_str()).unwrap_or("");
                let hold_id = finding.get("hold_id").and_then(|v| v.as_str()).unwrap_or("");
                let mut prefix = format!(
                    "shot {}: {}",
                    check.get("shot").map(|v| v.py_str()).unwrap_or_default(),
                    code
                );
                if !hold_id.is_empty() {
                    prefix = format!("{} {}", prefix, hold_id);
                }
                parts.push(format!("{}: {}", prefix, message));
            }
        }
    }
    let mut message = parts.join("; ");
    if override_ {
        message = format!("{}; operator override does not bypass a hold hit", message);
    }
    result(
        "BLOCKED",
        "NOT_COMPUTABLE",
        "JEV_HOLD",
        true,
        &message,
        holds,
        checks,
        false,
        false,
        if override_ { override_source } else { "" },
    )
}

fn unreachable(holds: &[Value], reason: &str, override_: bool, override_source: &str) -> Value {
    if override_ {
        let mut record = Value::object();
        record.set("event", Value::str("JEV_OVERRIDE"));
        record.set(
            "source",
            Value::str(if override_source.is_empty() {
                "flag"
            } else {
                override_source
            }),
        );
        record.set("reason", Value::str("JEV_UNREACHABLE"));
        record.set("detail", Value::str(reason));
        record.set("shots_judged", Value::array());
        eprintln!(
            "JEV_OVERRIDE {}",
            json::dumps(&record, 0, true, false, true)
        );
        return result(
            "PASS",
            "PROPOSED",
            "JEV_OVERRIDE",
            false,
            &format!(
                "Jev is unreachable ({}); operator override allowed the spend",
                reason
            ),
            holds,
            &[],
            true,
            true,
            if override_source.is_empty() {
                "flag"
            } else {
                override_source
            },
        );
    }
    result(
        "BLOCKED",
        "NOT_COMPUTABLE",
        "JEV_UNREACHABLE",
        true,
        &format!("Jev is unreachable: {}", reason),
        holds,
        &[],
        false,
        false,
        "",
    )
}

pub fn gate_prompts(
    document: &Value,
    prompts: Result<Vec<Value>, String>,
    override_: bool,
    override_source: &str,
    verdicts_path: Option<&str>,
) -> Value {
    match prompts {
        Err(msg) => check_before_spend(Err(msg), &[], override_, override_source, verdicts_path),
        Ok(p) => {
            let mut result = check_before_spend(
                hold_list(document),
                &p,
                override_,
                override_source,
                verdicts_path,
            );
            let warnings = action_warnings(document, &p);
            if !warnings.is_empty() {
                result.set("lint_warnings", Value::Array(warnings));
            }
            result
        }
    }
}

pub fn attach_gate(payload: &mut Value, gate: &Value, ledger_path: Option<&str>) -> Option<String> {
    let mut entry = Value::object();
    entry.set("kind", Value::str("jev_gate"));
    entry.set("checked_before_spend", Value::Bool(true));
    entry.set("result", gate.clone());
    payload.set("jev_gate", gate.clone());
    payload.set("run_ledger", Value::Array(vec![entry.clone()]));
    if let Some(path) = ledger_path {
        if let Err(e) = append_run_ledger(path, &entry) {
            return Some(e);
        }
    }
    None
}

pub fn append_run_ledger(path: &str, entry: &Value) -> Result<(), String> {
    let raw = match crate::io::load_structured(path) {
        Ok(v) => v,
        Err(_) if !std::path::Path::new(path).exists() => {
            let mut o = Value::object();
            o.set("entries", Value::array());
            o
        }
        Err(e) => return Err(format!("LEDGER_INVALID {}", e)),
    };
    if !raw.is_object() {
        return Err("LEDGER_INVALID run ledger must be an object".into());
    }
    let entries = match raw.get("entries") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        _ => return Err("LEDGER_INVALID run ledger entries must be a list".into()),
    };
    let mut updated = raw.clone();
    let mut next = entries;
    next.push(entry.clone());
    updated.set("entries", Value::Array(next));
    crate::io::write_structured(path, &updated).map_err(|e| format!("LEDGER_WRITE_FAILED {}", e))
}

fn action_warnings(document: &Value, prompts: &[Value]) -> Vec<Value> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for prompt in prompts {
        let text = prompt.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        let shot = prompt.get("shot").and_then(|v| v.as_str()).unwrap_or("");
        let frame = frame_for_shot(document, shot);
        let mut warnings = Vec::new();
        if let Some(prop) = unlocked_prop(text) {
            warnings.push((
                "PROP_LETTERING_UNLOCKED",
                format!(
                    "PROP_LETTERING_UNLOCKED: the prop '{prop}' is named without an unbranded lock phrase, so the generator may print lettering on it"
                ),
                "name the prop as unbranded with no printed lettering on it, or keep the printed surface out of frame",
            ));
        }
        if action_missing(text, frame) {
            warnings.push((
                "ACTION_NOT_COMPLETED",
                "ACTION_NOT_COMPLETED: the shot shows people or hands but names no action verb the hands complete".to_string(),
                "name the action as a verb the hands complete inside the shot (for example: sets the box on the stack, then caps the marker)",
            ));
        }
        for (code, message, suggestion) in warnings {
            let key = format!("{code}:{shot}");
            if !seen.insert(key) {
                continue;
            }
            let mut row = Value::object();
            row.set("code", Value::str(code));
            row.set("message", Value::str(&message));
            row.set("suggestion", Value::str(suggestion));
            row.set("shot", Value::str(shot));
            found.push(row);
        }
    }
    found
}

fn unlocked_prop(text: &str) -> Option<String> {
    const PROPS: &[&str] = &[
        "smartphone", "phone", "tablet", "laptop", "marker", "pencil", "bottle", "mug", "cup",
        "pen", "box", "bag", "shoe", "sneaker", "cap", "jacket", "shirt", "hoodie", "label",
        "package", "carton", "can",
    ];
    let lower = text.to_ascii_lowercase();
    for clause in lower.split(|c| matches!(c, '.' | ';' | ',')) {
        let words: Vec<&str> = clause.split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()).collect();
        for word in words {
            let stem = word.strip_suffix('s').unwrap_or(word);
            if PROPS.contains(&word) || PROPS.contains(&stem) {
                let locked = clause.contains("unbranded")
                    || clause.contains("no lettering")
                    || clause.contains("no letters")
                    || clause.contains("no printing")
                    || clause.contains("no printed")
                    || clause.contains("unlabelled")
                    || clause.contains("unlabeled")
                    || clause.contains("no logo")
                    || clause.contains("no brand");
                if !locked {
                    return Some(word.to_string());
                }
            }
        }
    }
    None
}

fn frame_for_shot<'a>(document: &'a Value, shot: &str) -> Option<&'a Value> {
    let frames = document.get("frames").and_then(|v| v.as_array())?;
    frames.iter().find(|frame| {
        frame
            .get("frame_id")
            .and_then(|v| v.as_str())
            .map(|id| id == shot)
            .unwrap_or(false)
    })
}

fn action_missing(text: &str, frame: Option<&Value>) -> bool {
    let lower = text.to_ascii_lowercase();
    let has_hands = lower.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w == "hand" || w == "hands");
    let cast = frame
        .and_then(|f| f.get("characters").or_else(|| f.get("cast")))
        .map(|v| match v {
            Value::Str(s) => !s.trim().is_empty(),
            Value::Array(a) => !a.is_empty(),
            _ => false,
        })
        .unwrap_or(false);
    if !cast && !has_hands {
        return false;
    }
    let action = frame.and_then(|f| f.get("action"));
    let source = match action {
        Some(Value::Str(s)) => s.clone(),
        Some(Value::Object(_)) => {
            let mut parts = Vec::new();
            for key in ["verb", "path_or_change", "subject"] {
                if let Some(s) = action.and_then(|a| a.get(key)).and_then(|v| v.as_str()) {
                    parts.push(s.to_string());
                }
            }
            parts.join(" ")
        }
        _ if action.is_none() && has_hands => text.to_string(),
        _ => String::new(),
    };
    !( !source.trim().is_empty() && completion_verb(&source) )
}

fn completion_verb(source: &str) -> bool {
    const VERBS: &[&str] = &[
        "set", "place", "put", "lift", "raise", "lower", "press", "push", "pull", "tap", "write",
        "finish", "cap", "uncap", "open", "close", "hand", "give", "take", "pick", "drop", "turn",
        "slide", "stick", "tape", "tear", "hold", "fold", "wrap", "stack", "click", "sign", "draw",
        "point",
    ];
    let lower = source.to_ascii_lowercase();
    for word in lower.split(|c: char| !c.is_ascii_alphanumeric()) {
        for verb in VERBS {
            if word == *verb
                || word == format!("{verb}s")
                || word == format!("{verb}es")
                || word == format!("{verb}ed")
                || word == format!("{verb}d")
                || word == format!("{verb}ing")
            {
                return true;
            }
        }
    }
    false
}
