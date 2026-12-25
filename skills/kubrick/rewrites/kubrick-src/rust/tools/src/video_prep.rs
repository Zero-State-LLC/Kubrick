use crate::capabilities::round4;
use crate::io::load_structured;
use crate::retime::{load_takes, retime};
use crate::take_select::parse_take_overrides;
use crate::value::{as_number, Value};
use std::collections::HashSet;
use std::path::Path;

pub fn closed(action: &str, code: &str, message: &str) -> Value {
    let mut p = Value::object();
    p.set("status", Value::str("NOT_COMPUTABLE"));
    p.set("authority", Value::str("NOT_COMPUTABLE"));
    p.set("action", Value::str(action));
    p.set("code", Value::str(code));
    p.set("message", Value::str(message));
    p.set("executes", Value::Bool(false));
    p
}

pub fn rows_of(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items.iter().filter(|x| x.is_object()).cloned().collect(),
        _ => Vec::new(),
    }
}

pub fn frames_of(document: &Value) -> Vec<Value> {
    rows_of(document.get("frames"))
}

pub fn frame_label_matches(frame: &Value, shot: Option<&Value>) -> bool {
    let label = shot.map(|v| v.py_str()).unwrap_or_else(|| "None".into());
    ["frame_id", "shot_id"].iter().any(|key| {
        frame
            .get(key)
            .map(|v| !v.is_null() && v.py_str() == label)
            .unwrap_or(false)
    })
}

pub fn timeline(plan: &Value) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let mut cursor: f64 = 0.0;
    for row in rows_of(plan.get("edit_plan")) {
        let start_in = as_number(row.get("in"));
        let end_out = as_number(row.get("out"));
        match (start_in, end_out) {
            (Some(s), Some(e)) if e >= s => {
                let end = cursor + (e - s);
                let mut item = Value::object();
                item.set("shot", row.get("shot").cloned().unwrap_or(Value::Null));
                item.set("source", row.get("source").cloned().unwrap_or(Value::Null));
                item.set("in", Value::Float(s));
                item.set("out", Value::Float(e));
                item.set("start", Value::Float(round4(cursor)));
                item.set("end", Value::Float(round4(end)));
                out.push(item);
                cursor = end;
            }
            _ => {
                return Err(format!(
                    "edit_plan row for shot {} has invalid in/out",
                    py_repr_val(row.get("shot"))
                ))
            }
        }
    }
    Ok(out)
}

fn py_repr_val(v: Option<&Value>) -> String {
    match v {
        Some(Value::Str(s)) => format!("'{}'", s),
        Some(other) => other.py_str(),
        None => "None".into(),
    }
}

fn retake_labels(document: &Value, shots: &[String]) -> HashSet<String> {
    let mut labels: HashSet<String> = shots.iter().cloned().collect();
    for frame in frames_of(document) {
        if shots.iter().any(|s| frame_label_matches(&frame, Some(&Value::str(s)))) {
            for k in ["frame_id", "shot_id"] {
                if let Some(v) = frame.get(k) {
                    if !v.is_null() {
                        labels.insert(v.py_str());
                    }
                }
            }
        }
    }
    labels
}

pub fn canon_block(document: &Value, plan_path: &str) -> Option<String> {
    if !document.has("canon_locks") {
        return None;
    }
    let raw_path = document.get("canon_locks").and_then(|v| v.as_str()).unwrap_or("");
    if raw_path.trim().is_empty() {
        return Some("LOCK_CANON_UNREADABLE canon_locks must be a file path".into());
    }
    let base = Path::new(plan_path)
        .canonicalize()
        .ok()
        .and_then(|p| p.parent().map(|x| x.to_path_buf()))
        .unwrap_or_else(|| Path::new(".").to_path_buf());
    let path = resolve_canon(raw_path.trim(), &base);
    let loaded = match load_structured(path.to_str().unwrap_or("")) {
        Ok(v) => v,
        Err(e) => {
            return Some(format!(
                "LOCK_CANON_UNREADABLE cannot load canon locks {}: {}",
                path.display(),
                e
            ))
        }
    };
    let Some(canon) = canon_by_id(&loaded) else {
        return Some(format!(
            "LOCK_CANON_UNREADABLE canon locks {} has no locks list",
            path.display()
        ));
    };
    let mut found = Vec::new();
    if let Some(Value::Array(locks)) = document.get("locks") {
        for lock in locks {
            if lock.is_object() {
                found.extend(lock_drift(lock, &canon));
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    let first = &found[0];
    let rest = if found.len() > 1 {
        format!(" (+{} more)", found.len() - 1)
    } else {
        String::new()
    };
    Some(format!(
        "{} {}{}",
        first.0, first.1, rest
    ))
}

fn resolve_canon(path: &str, base: &Path) -> std::path::PathBuf {
    let p = Path::new(path);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    let mut folder = base.to_path_buf();
    loop {
        let candidate = folder.join(path);
        if candidate.is_file() {
            return candidate;
        }
        if !folder.pop() {
            break;
        }
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    let candidate = cwd.join(path);
    if candidate.is_file() {
        return candidate;
    }
    base.join(path)
}

fn canon_by_id(raw: &Value) -> Option<Vec<(String, Value)>> {
    let locks = raw.get("locks")?;
    let Value::Array(items) = locks else {
        return None;
    };
    let mut found = Vec::new();
    for lock in items {
        if let Some(id) = lock.get("id").and_then(|v| v.as_str()) {
            found.push((id.trim().to_string(), lock.clone()));
        }
    }
    Some(found)
}

fn line(v: Option<&Value>) -> Option<String> {
    v.and_then(|x| x.as_str())
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
}

fn lock_drift(lock: &Value, canon: &[(String, Value)]) -> Vec<(String, String)> {
    let ident = lock.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let named = lock.get("canon_id").and_then(|v| v.as_str()).unwrap_or("").trim();
    let canon_id = if named.is_empty() { ident.clone() } else { named.to_string() };
    if canon_id.is_empty() {
        return Vec::new();
    }
    let source = canon.iter().find(|(k, _)| k == &canon_id).map(|(_, v)| v);
    let Some(source) = source else {
        if canon_id != ident {
            return vec![(
                "LOCK_CANON_MISSING".into(),
                format!("lock {} names canon_id {}, not in canon", ident, canon_id),
            )];
        }
        return Vec::new();
    };
    let mut found = Vec::new();
    for field in ["positive", "negative"] {
        let mine = line(lock.get(field));
        let theirs = line(source.get(field));
        if mine != theirs {
            found.push((
                "LOCK_CANON_DRIFT".into(),
                format!("lock {} {} differs from canon {}", ident, field, canon_id),
            ));
        }
    }
    let mine_flag = lock.get("critical").and_then(|v| v.as_bool()) == Some(true);
    let canon_flag = source.get("critical").and_then(|v| v.as_bool()) == Some(true);
    if mine_flag != canon_flag {
        found.push((
            "LOCK_CANON_DRIFT".into(),
            format!("lock {} critical differs from canon {}", ident, canon_id),
        ));
    }
    found
}

pub enum Prepared {
    Closed(Value),
    Ready(Value, Value),
}

pub fn prepare(
    input: &str,
    provider: &str,
    takes_path: Option<&str>,
    take_flags: &[String],
    accept_clock_delta: bool,
    regenerate: Option<&[String]>,
) -> Prepared {
    let raw = match load_structured(input) {
        Ok(v) => v,
        Err(e) => {
            let message = if !Path::new(input).exists() {
                format!("cannot load plan: [Errno 2] No such file or directory: '{input}'")
            } else {
                format!("cannot load plan: {}", e)
            };
            return Prepared::Closed(closed("", "INPUT_INVALID", &message));
        }
    };
    if !raw.is_object() {
        return Prepared::Closed(closed("", "INPUT_INVALID", "storyboard plan must be a mapping"));
    }
    if let Some(drift) = canon_block(&raw, input) {
        let code = drift.split_whitespace().next().unwrap_or("LOCK_CANON_DRIFT");
        return Prepared::Closed(closed("", code, &drift));
    }
    let overrides = match parse_take_overrides(take_flags) {
        Ok(v) => v,
        Err(e) => return Prepared::Closed(closed("", "TAKE_OVERRIDE_INVALID", &e)),
    };
    let mut takes = match load_takes(takes_path) {
        Ok(v) => v,
        Err(e) => {
            return Prepared::Closed(closed(
                "",
                "INPUT_INVALID",
                &format!("cannot load takes: {}", e),
            ))
        }
    };
    if let Some(regen) = regenerate {
        if !regen.is_empty() {
            let drop = retake_labels(&raw, regen);
            if drop.iter().any(|d| overrides.contains_key(d)) {
                return Prepared::Closed(closed(
                    "",
                    "TAKE_OVERRIDE_INVALID",
                    "--take and --retake name the same shot",
                ));
            }
            takes.retain(|t| {
                let shot = t.get("shot").and_then(|v| v.as_str()).unwrap_or("").trim();
                !drop.contains(shot)
            });
        }
    }
    let plan = retime(
        &raw,
        provider,
        &takes,
        accept_clock_delta,
        &overrides,
    );
    if plan.get("status").and_then(|v| v.as_str()) != Some("PROPOSED") {
        return Prepared::Closed(closed(
            "",
            plan.get("code")
                .and_then(|v| v.as_str())
                .unwrap_or("RETIME_NOT_COMPUTABLE"),
            plan.get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("retime did not produce a PROPOSED plan"),
        ));
    }
    Prepared::Ready(raw, plan)
}

pub fn anchor_gate_text(text: &str) -> String {
    if !text.contains("jev_gate:") || !text.contains("run_ledger:") {
        return text.to_string();
    }
    let mut out = text.to_string();
    let mut n = 1;
    for key in ["hold_ids", "checks", "lint_warnings"] {
        n = anchor_pair(&mut out, &format!("  {key}:"), &format!("    {key}:"), n, true);
    }
    if out.contains("board_image_gate:") {
        let board_at = out.find("kind: board_image_gate").unwrap_or(0);
        n = anchor_size(&mut out, n, board_at);
        for key in ["checks", "warnings"] {
            n = anchor_pair_from(&mut out, &format!("    {key}:"), &format!("  {key}:"), n, false, board_at);
        }
        n = anchor_pair_from(&mut out, "    backends:", "  backends:", n, false, board_at);
        n = anchor_pair_from(&mut out, "    locks:", "  locks:", n, false, board_at);
        n = anchor_pair_from(&mut out, "    receipts:", "  receipts:", n, false, board_at);
    }
    out
}

fn anchor_size(out: &mut String, n: i32, from: usize) -> i32 {
    let Some(pos) = find_line(out, "      size:", from) else {
        return n;
    };
    let rest = out[pos + "      size:".len()..].to_string();
    if !rest.starts_with('\n') {
        return n;
    }
    let mut block = String::from("      size:");
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if offset > 0 && !line.starts_with("      - ") && !line.starts_with("        ") {
            break;
        }
        if offset > 0 && line.starts_with("      - ") {
            block.push_str(line);
        } else if offset == 0 {
            block.push('\n');
        } else {
            break;
        }
        offset += line.len();
    }
    let anchor_block = block.replacen("      size:", &format!("      size: &id{n:03}"), 1);
    out.replace_range(pos..pos + block.len(), &anchor_block);
    let alias = format!("          size: *id{n:03}\n");
    let search = pos + anchor_block.len();
    if let Some(pos2) = find_line(out, "          size:", search) {
        let tail = out[pos2 + "          size:".len()..].to_string();
        let mut cut = 0;
        for line in tail.split_inclusive('\n') {
            if cut > 0 && !line.starts_with("          - ") {
                break;
            }
            cut += line.len();
            if cut > 0 && !line.starts_with("          - ") && cut == line.len() {
                break;
            }
        }
        // replace size line plus following list items
        let mut end = pos2 + "          size:".len();
        let after = out[end..].to_string();
        let mut consumed = 0;
        let mut started = false;
        for line in after.split_inclusive('\n') {
            if !started {
                started = true;
                consumed += line.len();
                continue;
            }
            if line.starts_with("          - ") {
                consumed += line.len();
            } else {
                break;
            }
        }
        end += consumed;
        out.replace_range(pos2..end, &alias);
    }
    n + 1
}

fn find_line(text: &str, needle: &str, from: usize) -> Option<usize> {
    let mut offset = from;
    for line in text[from..].split_inclusive('\n') {
        if line.starts_with(needle) {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

fn anchor_pair(out: &mut String, first: &str, second: &str, n: i32, first_is_top: bool) -> i32 {
    anchor_pair_from(out, first, second, n, first_is_top, 0)
}

fn anchor_pair_from(out: &mut String, first: &str, second: &str, n: i32, first_is_top: bool, from: usize) -> i32 {
    let Some(rel) = find_line(out, first, from) else {
        return n;
    };
    let pos = rel;
    if out[pos..].starts_with(&format!("{first} &id")) || out[pos..].starts_with(&format!("{first} *id")) {
        return n;
    }
    let after = &out[pos + first.len()..];
    if !(after.starts_with(" []") || after.starts_with(" {}") || after.starts_with('\n')) {
        return n;
    }
    let anchor = format!("{first} &id{n:03}");
    out.replace_range(pos..pos + first.len(), &anchor);
    let search_from = pos + anchor.len();
    let Some(pos2) = find_line(out, second, search_from) else {
        return n + 1;
    };
    let alias = format!("{second} *id{n:03}");
    let rest = out[pos2 + second.len()..].to_string();
    let mut cut = if rest.starts_with(" []") {
        3
    } else if rest.starts_with(" {}") {
        3
    } else {
        let mut cut = rest.len();
        let mut offset: usize = 0;
        for line in rest.split_inclusive('\n') {
            if offset > 0
                && (line.starts_with("action:")
                    || line.starts_with("board_image_gate:")
                    || (first_is_top
                        && line.starts_with("    ")
                        && line.as_bytes().get(4).map(|b| b.is_ascii_alphabetic()).unwrap_or(false))
                    || (!first_is_top
                        && line.starts_with("  ")
                        && !line.starts_with("    ")
                        && line.as_bytes().get(2).map(|b| b.is_ascii_alphabetic()).unwrap_or(false)))
            {
                cut = offset.saturating_sub(1);
                break;
            }
            offset += line.len();
        }
                        cut
                    };
    if cut == rest.len() && rest.ends_with('\n') {
        cut = cut.saturating_sub(1);
    }
    out.replace_range(pos2..pos2 + second.len() + cut, &alias);
    n + 1
}

pub fn emit(output: Option<&str>, action: &str, mut payload: Value) -> i32 {
    payload.set("action", Value::str(action));
    if !payload.has("executes") {
        payload.set("executes", Value::Bool(false));
    }
    if let Some(path) = output {
        if let Err(e) = crate::io::write_structured(path, &payload) {
            eprintln!("{}", e);
            return 1;
        }
    } else {
        print!("{}", anchor_gate_text(&crate::yaml::dump(&payload)));
        println!();
    }
    if payload.get("status").and_then(|v| v.as_str()) == Some("PROPOSED") {
        0
    } else {
        4
    }
}
