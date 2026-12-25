use crate::capabilities::{capabilities_for, generation_seconds, round4};
use crate::io::load_structured;
use crate::storyboard::{
    chain_source, duration_warnings, frame_id, frames_of, opens_with_exit, planned_duration,
    shot_labels, shot_name,
};
use crate::take_select::{select_take, unknown_override};
use crate::value::{as_number, Value};
use std::collections::HashMap;

pub fn retime(
    document: &Value,
    provider: &str,
    takes: &[Value],
    accept_clock_delta: bool,
    overrides: &HashMap<String, String>,
) -> Value {
    let name = {
        let n = provider.trim().to_ascii_lowercase();
        if n.is_empty() {
            "generic".into()
        } else {
            n
        }
    };
    let caps = capabilities_for(&name);
    if caps.get("video").and_then(|v| v.as_bool()) != Some(true) {
        return closed(&name, "NO_FEASIBLE_PLAN", &format!("provider {} does not support video", name));
    }
    let frames = frames_of(document);
    if frames.is_empty() {
        return closed(&name, "NO_FEASIBLE_PLAN", "retime needs at least one frame");
    }
    let mut known = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        known.extend(shot_labels(frame, (i + 1) as i32));
    }
    if let Some(stray) = unknown_override(overrides, &known) {
        return closed(
            &name,
            "TAKE_NOT_FOUND",
            stray.get("message").and_then(|v| v.as_str()).unwrap_or(""),
        );
    }
    let missing = duration_warnings(&frames);
    let usable: Vec<Value> = takes.iter().filter(|t| t.is_object()).cloned().collect();
    let threshold = threshold(&name, document);
    let script = round4(frames.iter().map(planned_duration).sum());
    match assemble(&frames, &name, &usable, threshold, overrides) {
        Err(msg) => {
            let code = if msg.starts_with("TAKE_") {
                msg.split(':').next().unwrap_or("NO_FEASIBLE_PLAN")
            } else {
                "NO_FEASIBLE_PLAN"
            };
            let mut payload = closed(&name, code, &msg);
            payload.set("script_clock", num(script));
            note(missing, payload)
        }
        Ok((generation, edits, generated_clock)) => {
            let final_clock = edited_runtime(&edits);
            let delta = round4(final_clock - script);
            if delta.abs() > 1e-6 && !accepted(document, accept_clock_delta) {
                let mut payload = closed(
                    &name,
                    "CLOCK_DELTA_UNACCEPTED",
                    &format!(
                        "script clock {} and final clock {} differ by {}; set accept_clock_delta to continue",
                        py_num(script),
                        py_num(final_clock),
                        py_num(delta)
                    ),
                );
                payload.set("script_clock", num(script));
                payload.set("final_clock", num(final_clock));
                payload.set("generated_clock", num(generated_clock));
                payload.set("delta", num(delta));
                payload.set("generation_plan", Value::Array(generation));
                payload.set("edit_plan", Value::Array(edits));
                return note(missing, payload);
            }
            let mut payload = Value::object();
            payload.set("status", Value::str("PROPOSED"));
            payload.set("authority", Value::str("PROPOSED"));
            payload.set("action", Value::str("retime"));
            payload.set("provider", Value::str(&name));
            payload.set("script_clock", num(script));
            payload.set("final_clock", num(final_clock));
            payload.set("generated_clock", num(generated_clock));
            payload.set("delta", num(delta));
            payload.set(
                "accept_clock_delta",
                Value::Bool(accepted(document, accept_clock_delta)),
            );
            payload.set("generation_plan", Value::Array(generation));
            payload.set("edit_plan", Value::Array(edits));
            note(missing, payload)
        }
    }
}

fn py_num(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        crate::value::py_float(n)
    }
}

fn num(n: f64) -> Value {
    if n.fract() == 0.0 {
        Value::Float(n) // YAML dump of 8.0 stays 8.0 if Float; Python round returns float
    } else {
        Value::Float(n)
    }
}

fn threshold(provider: &str, document: &Value) -> f64 {
    if let Some(n) = as_number(document.get("short_beat_threshold_seconds")) {
        return n;
    }
    as_number(capabilities_for(provider).get("short_beat_threshold_seconds")).unwrap_or(2.0)
}

fn accepted(document: &Value, flag: bool) -> bool {
    flag || document.get("accept_clock_delta").and_then(|v| v.as_bool()) == Some(true)
}

fn closed(provider: &str, code: &str, message: &str) -> Value {
    let mut p = Value::object();
    p.set("status", Value::str("NOT_COMPUTABLE"));
    p.set("authority", Value::str("NOT_COMPUTABLE"));
    p.set("action", Value::str("retime"));
    p.set("provider", Value::str(provider));
    p.set("code", Value::str(code));
    p.set("message", Value::str(message));
    p
}

fn note(missing: Vec<Value>, mut payload: Value) -> Value {
    if !missing.is_empty() {
        payload.set("prep_warnings", Value::Array(missing));
    }
    payload
}

fn usable(take: &Value, planned: f64) -> bool {
    let Some(trim) = take.get("trim") else {
        return false;
    };
    if !trim.is_object() {
        return false;
    }
    let start = as_number(trim.get("in"));
    let end = as_number(trim.get("out"));
    match (start, end) {
        (Some(s), Some(e)) => e - s + 1e-9 >= planned,
        _ => false,
    }
}

fn take_for(
    takes: &[Value],
    frame: &Value,
    index: i32,
    planned: f64,
    overrides: &HashMap<String, String>,
) -> Result<Option<Value>, String> {
    let labels = shot_labels(frame, index);
    let matches: Vec<Value> = takes
        .iter()
        .filter(|t| {
            t.get("shot")
                .and_then(|v| v.as_str())
                .map(|s| labels.iter().any(|l| l == s.trim()))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    let has_override = labels.iter().any(|l| overrides.contains_key(l));
    if !has_override
        && !matches
            .iter()
            .any(|t| t.get("selected").and_then(|v| v.as_bool()) == Some(true))
    {
        for take in &matches {
            if usable(take, planned) {
                return Ok(Some(take.clone()));
            }
        }
        return Ok(None);
    }
    let (chosen, issue) = select_take(&matches, &labels, &frame_id(frame, index), overrides);
    if let Some(issue) = issue {
        return Err(format!(
            "{}: {}",
            issue.get("code").and_then(|v| v.as_str()).unwrap_or(""),
            issue.get("message").and_then(|v| v.as_str()).unwrap_or("")
        ));
    }
    let Some(chosen) = chosen else {
        return Ok(None);
    };
    if !usable(&chosen, planned) {
        return Err(format!(
            "TAKE_UNUSABLE: selected take {} for shot {} has no trim covering {}s",
            chosen.get("take_id").map(|v| v.py_str()).unwrap_or_else(|| "None".into()),
            frame_id(frame, index),
            py_num(planned)
        ));
    }
    Ok(Some(chosen))
}

fn separate(frame: &Value, provider: &str, threshold: f64, reused: bool) -> bool {
    if reused || chain_source(frame).is_some() {
        return true;
    }
    let caps = capabilities_for(provider);
    if caps.get("is_multi_shot_single_clip").and_then(|v| v.as_bool()) == Some(true)
        && planned_duration(frame) <= threshold
    {
        return true;
    }
    caps.get("multi_shot").and_then(|v| v.as_bool()) != Some(true)
}

fn too_long(provider: &str, generated: f64) -> Option<String> {
    let maximum = as_number(capabilities_for(provider).get("max_duration_seconds"));
    match maximum {
        Some(m) if m > 0.0 && generated > m => Some(format!(
            "NO_FEASIBLE_PLAN generated {}s exceeds {} maximum {}s",
            py_num(generated),
            provider,
            py_num(m)
        )),
        _ => None,
    }
}

fn clip_seconds(provider: &str, planned_sum: f64) -> f64 {
    let floor = as_number(capabilities_for(provider).get("min_duration_seconds")).unwrap_or(0.0);
    round4(planned_sum.max(floor))
}

fn entry(
    shot: &str,
    frame_key: &str,
    mode: &str,
    start: f64,
    end: f64,
    planned: f64,
    generated: f64,
    clip_id: Option<&str>,
) -> Value {
    let mut row = Value::object();
    row.set("shot", Value::str(shot));
    row.set("frame_id", Value::str(frame_key));
    row.set("mode", Value::str(mode));
    row.set("edit_in", Value::Float(start));
    row.set("edit_out", Value::Float(end));
    row.set("planned_seconds", Value::Float(planned));
    row.set("generated_seconds", Value::Float(generated));
    if let Some(c) = clip_id {
        row.set("clip_id", Value::str(c));
    }
    row
}

fn edit(shot: &str, source: &str, start: f64, end: f64) -> Value {
    let mut row = Value::object();
    row.set("shot", Value::str(shot));
    row.set("source", Value::str(source));
    row.set("in", Value::Float(start));
    row.set("out", Value::Float(end));
    row
}

fn groups(
    frames: &[Value],
    provider: &str,
    takes: &[Value],
    threshold: f64,
    overrides: &HashMap<String, String>,
) -> Result<Vec<Vec<(i32, Value, Option<Value>)>>, String> {
    let mut groups = Vec::new();
    let mut current = Vec::new();
    for (i, frame) in frames.iter().enumerate() {
        let index = (i + 1) as i32;
        let planned = planned_duration(frame);
        let take = take_for(takes, frame, index, planned, overrides)?;
        let reused = take.is_some();
        if separate(frame, provider, threshold, reused) {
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
    Ok(groups)
}

fn one_shot(
    provider: &str,
    index: i32,
    frame: &Value,
    take: Option<&Value>,
) -> Result<(Value, Value, f64), String> {
    let planned = planned_duration(frame);
    let shot = shot_name(frame, index);
    let frame_key = frame_id(frame, index);
    if let Some(take) = take {
        let window = take.get("trim").cloned().unwrap_or_else(Value::object);
        let start = as_number(window.get("in")).unwrap_or(0.0);
        let end = as_number(window.get("out")).unwrap_or(planned);
        let origin = take
            .get("source_clip")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| shot.clone());
        return Ok((
            entry(&shot, &frame_key, "reuse_take", start, end, planned, 0.0, None),
            edit(&shot, &origin, start, end),
            0.0,
        ));
    }
    let chained = chain_source(frame).is_some();
    let (generated, hold) = generation_seconds(planned, chained, opens_with_exit(frame), provider);
    let start = hold;
    let end = round4(hold + planned);
    if let Some(blocked) = too_long(provider, generated) {
        return Err(blocked);
    }
    Ok((
        entry(
            &shot,
            &frame_key,
            "new_generation",
            start,
            end,
            planned,
            generated,
            None,
        ),
        edit(&shot, "generate", start, end),
        generated,
    ))
}

fn shared(
    provider: &str,
    members: &[(i32, Value, Option<Value>)],
    clip_id: &str,
) -> Result<(Vec<Value>, Vec<Value>, f64), String> {
    let planned_sum = round4(members.iter().map(|(_, f, _)| planned_duration(f)).sum());
    let generated = clip_seconds(provider, planned_sum);
    if let Some(blocked) = too_long(provider, generated) {
        return Err(blocked);
    }
    let mut rows = Vec::new();
    let mut edits = Vec::new();
    let mut cursor: f64 = 0.0;
    for (index, frame, _) in members {
        let planned = planned_duration(frame);
        let end = round4(cursor + planned);
        let shot = shot_name(frame, *index);
        rows.push(entry(
            &shot,
            &frame_id(frame, *index),
            "in_multi_shot_clip",
            cursor,
            end,
            planned,
            generated,
            Some(clip_id),
        ));
        edits.push(edit(&shot, clip_id, cursor, end));
        cursor = end;
    }
    Ok((rows, edits, generated))
}

fn edited_runtime(edits: &[Value]) -> f64 {
    let mut total: f64 = 0.0;
    for edit in edits {
        let start = as_number(edit.get("in")).unwrap_or(0.0);
        let end = as_number(edit.get("out"));
        let width = end.unwrap_or(start) - start;
        total = round4(total + round4(width));
    }
    total
}

fn assemble(
    frames: &[Value],
    provider: &str,
    takes: &[Value],
    threshold: f64,
    overrides: &HashMap<String, String>,
) -> Result<(Vec<Value>, Vec<Value>, f64), String> {
    let mut generation = Vec::new();
    let mut edits = Vec::new();
    let mut generated_clock: f64 = 0.0;
    let mut clip_index = 0;
    for group in groups(frames, provider, takes, threshold, overrides)? {
        if group.len() == 1 {
            let (row, edit, generated) =
                one_shot(provider, group[0].0, &group[0].1, group[0].2.as_ref())?;
            generation.push(row);
            edits.push(edit);
            generated_clock = round4(generated_clock + generated);
            continue;
        }
        clip_index += 1;
        let (rows, shared_edits, generated) =
            shared(provider, &group, &format!("clip-{}", clip_index))?;
        generation.extend(rows);
        edits.extend(shared_edits);
        generated_clock = round4(generated_clock + generated);
    }
    Ok((generation, edits, generated_clock))
}

pub fn load_takes(path: Option<&str>) -> Result<Vec<Value>, String> {
    let Some(path) = path else {
        return Ok(Vec::new());
    };
    if path.is_empty() {
        return Ok(Vec::new());
    }
    let loaded = load_structured(path)?;
    if let Some(items) = loaded.as_array() {
        return Ok(items.iter().filter(|x| x.is_object()).cloned().collect());
    }
    if loaded.is_object() {
        if let Some(Value::Array(raw)) = loaded.get("takes") {
            return Ok(raw.iter().filter(|x| x.is_object()).cloned().collect());
        }
    }
    Ok(Vec::new())
}
