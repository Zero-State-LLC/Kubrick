// Port of tools/board_calibration/gate_run.py (dry-run questions; live judge not compared)
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::env;
use std::fs;
use std::path::PathBuf;

fn prefix(name: &str) -> String {
    format!("Answer only yes or no. Look at the character {name} in this image. ")
}

fn split_clauses(text: &str) -> Vec<String> {
    let trimmed = text.trim().trim_end_matches('.');
    let mut parts = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ',' || chars[i] == ';' {
            parts.push(cur.trim().to_string());
            cur.clear();
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        // split on " and " only when next starts no/not/never
        if i + 5 <= chars.len() {
            let window: String = chars[i..].iter().take(5).collect::<String>().to_ascii_lowercase();
            if window.starts_with(" and ") {
                let rest: String = chars[i + 5..].iter().collect::<String>().to_ascii_lowercase();
                if rest.starts_with("no ") || rest.starts_with("not ") || rest.starts_with("never ")
                {
                    parts.push(cur.trim().to_string());
                    cur.clear();
                    i += 5;
                    continue;
                }
            }
        }
        cur.push(chars[i]);
        i += 1;
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    let mut clauses = Vec::new();
    for part in parts {
        if part.is_empty() {
            continue;
        }
        let low = part.to_ascii_lowercase();
        let starts = low.starts_with("no ")
            || low.starts_with("not ")
            || low.starts_with("never ")
            || low.contains(" never ");
        if !clauses.is_empty() && !starts {
            let last = clauses.len() - 1;
            clauses[last] = format!("{}, {part}", clauses[last]);
        } else {
            clauses.push(part);
        }
    }
    clauses
}

fn clause_question(clause: &str) -> (String, String) {
    let lowered = clause.to_ascii_lowercase();
    for neg in ["no ", "not "] {
        if lowered.starts_with(neg) {
            return (
                format!("Does the character show any {}?", clause[neg.len()..].trim()),
                "no".into(),
            );
        }
    }
    if let Some(idx) = lowered.find(" never ") {
        let subject = clause[..idx].trim();
        let rest = clause[idx + 7..].trim();
        let mut words = rest.splitn(2, char::is_whitespace);
        let verb = words.next().unwrap_or("");
        let tail = words.next().unwrap_or("");
        let tail = if tail.is_empty() {
            String::new()
        } else {
            format!(" {tail}")
        };
        return (format!("Does {subject} {verb}{tail}?"), "no".into());
    }
    let finite = [" is ", " are ", " has ", " have ", " stays ", " stay "]
        .iter()
        .any(|w| format!(" {lowered} ").contains(w));
    if finite {
        (
            format!("Is it true in this image that {clause}?"),
            "yes".into(),
        )
    } else {
        (format!("Does the character show {clause}?"), "yes".into())
    }
}

fn default_severity(question: &str) -> &'static str {
    let q = question.to_ascii_lowercase();
    if q.split(|c: char| !c.is_ascii_alphabetic())
        .any(|w| w == "left" || w == "right")
    {
        "warn"
    } else {
        "block"
    }
}

fn expect_text(v: Option<&Json>) -> String {
    match v {
        Some(Json::Bool(true)) => "yes".into(),
        Some(Json::Bool(false)) => "no".into(),
        Some(Json::Str(s)) if !s.is_empty() => s.trim().to_ascii_lowercase(),
        _ => "yes".into(),
    }
}

fn lock_text(row: &Json) -> String {
    row.get_str("negative")
        .or_else(|| row.get_str("positive"))
        .or_else(|| row.get_str("text"))
        .unwrap_or("")
        .to_string()
}

fn lock_questions(doc: &Json, name: &str, spec: &Json) -> Vec<(String, String, String, String)> {
    let mut rows: Vec<(String, String, Json)> = Vec::new();
    for key in ["character_locks", "locks"] {
        if let Some(arr) = spec.get(key).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    if !s.trim().is_empty() {
                        rows.push((s.trim().into(), s.trim().into(), Json::Object(vec![])));
                    }
                } else if item.is_object() {
                    let text = lock_text(item);
                    if !text.is_empty() || item.get("checks").is_some() {
                        let id = item.get_str("id").unwrap_or(&text).to_string();
                        rows.push((id, text, item.clone()));
                    }
                }
            }
        }
    }
    if let Some(arr) = doc.get("locks").and_then(|v| v.as_array()) {
        for item in arr {
            if item.get_str("character") != Some(name) {
                continue;
            }
            let text = lock_text(item);
            if !text.is_empty() || item.get("checks").is_some() {
                let id = item.get_str("id").unwrap_or(&text).to_string();
                rows.push((id, text, item.clone()));
            }
        }
    }
    let mut candidates = Vec::new();
    for (lock_id, text, row) in rows {
        if let Some(checks) = row.get("checks").and_then(|v| v.as_array()) {
            for check in checks {
                let question = check.get_str("question").unwrap_or("").trim().to_string();
                let expect = expect_text(check.get("expect"));
                let sev = check
                    .get_str("severity")
                    .or_else(|| row.get_str("severity"))
                    .unwrap_or_else(|| default_severity(&question));
                candidates.push((lock_id.clone(), expect, sev.to_string(), question));
            }
        } else if !text.is_empty() {
            for clause in split_clauses(&text) {
                let (body, expect) = clause_question(&clause);
                let question = prefix(name) + &body;
                let sev = row
                    .get_str("severity")
                    .unwrap_or_else(|| default_severity(&body));
                candidates.push((lock_id.clone(), expect, sev.to_string(), question));
            }
        }
    }
    if let Some(arr) = spec.get("board_checks").and_then(|v| v.as_array()) {
        for item in arr {
            let question = item.get_str("question").unwrap_or("").to_string();
            let expect = expect_text(item.get("expect"));
            let sev = item
                .get_str("severity")
                .unwrap_or_else(|| default_severity(&question));
            let id = item.get_str("id").unwrap_or(&question).to_string();
            candidates.push((id, expect, sev.to_string(), question));
        }
    }
    // merge duplicates by question
    let mut out: Vec<(String, String, String, String)> = Vec::new();
    let mut seen: Vec<(String, usize)> = Vec::new();
    for c in candidates {
        let key = c.3.to_ascii_lowercase();
        if let Some((_, idx)) = seen.iter().find(|(k, _)| k == &key) {
            if c.2 == "block" {
                out[*idx].2 = "block".into();
            }
        } else {
            seen.push((key, out.len()));
            out.push(c);
        }
    }
    out
}

fn main() {
    let root = skill_root();
    let argv: Vec<String> = env::args().skip(1).collect();
    let mut locks = None;
    let mut plan = None;
    let mut character = None;
    let mut dry = false;
    let mut out = None;
    let mut manifest = root
        .join("evals/calibration/board-image-ep01/manifest.json")
        .to_string_lossy()
        .into_owned();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--locks" => {
                i += 1;
                locks = argv.get(i).cloned();
            }
            "--plan" => {
                i += 1;
                plan = argv.get(i).cloned();
            }
            "--character" => {
                i += 1;
                character = argv.get(i).cloned();
            }
            "--manifest" => {
                i += 1;
                if let Some(v) = argv.get(i) {
                    manifest = v.clone();
                }
            }
            "--out" => {
                i += 1;
                out = argv.get(i).cloned();
            }
            "--dry-run" => dry = true,
            _ => {}
        }
        i += 1;
    }
    if locks.is_none() && plan.is_none() {
        eprintln!("gate_run.py: error: one of the arguments --locks --plan is required");
        std::process::exit(2);
    }
    if out.is_none() {
        eprintln!("gate_run.py: error: the following arguments are required: --out");
        std::process::exit(2);
    }
    let man_text = fs::read_to_string(&manifest).unwrap_or_else(|_| {
        eprintln!("{manifest}: not a calibration manifest (no items list)");
        std::process::exit(1);
    });
    let man = parse_json(&man_text).unwrap();
    let src = locks.clone().or(plan.clone()).unwrap();
    let text = fs::read_to_string(&src).unwrap();
    let doc = if src.ends_with(".json") {
        parse_json(&text).unwrap()
    } else {
        parse_yaml(&text).unwrap()
    };
    let character = character
        .or_else(|| man.get_str("character").map(|s| s.to_string()))
        .unwrap_or_default();
    let mut spec = Json::Object(vec![]);
    if doc.get("characters").is_some() {
        if let Some(ch) = doc.get("characters").and_then(|c| c.get(&character)) {
            spec = ch.clone();
        }
    }
    let mut board_checks = spec
        .get("board_checks")
        .and_then(|v| v.as_array())
        .map(|a| a.to_vec())
        .unwrap_or_default();
    if let Some(extra) = man.get("board_checks").and_then(|v| v.as_array()) {
        board_checks.extend(extra.iter().cloned());
    }
    if let Json::Object(pairs) = &mut spec {
        pairs.retain(|(k, _)| k != "board_checks");
        pairs.push(("board_checks".into(), Json::Array(board_checks)));
    } else {
        spec = Json::Object(vec![("board_checks".into(), Json::Array(board_checks))]);
    }
    let questions = lock_questions(&doc, &character, &spec);
    for (lock_id, expect, severity, question) in &questions {
        let tail = question.rsplit("image. ").next().unwrap_or(question);
        println!("{lock_id} {expect} {severity} {tail}");
    }
    if dry {
        return;
    }
    eprintln!(
        "gate_run: live LoopbackVlmJudge scoring was not compared; re-run with --dry-run or the Python original"
    );
    std::process::exit(2);
}
