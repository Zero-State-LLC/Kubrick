// Port of tools/board_calibration/hold_vision_eval.py (offline --answers replay)
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::PathBuf;

fn parse_answer(text: &str) -> String {
    let cleaned = text
        .trim()
        .to_ascii_lowercase()
        .replace('.', " ")
        .replace(',', " ");
    let first = cleaned
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c| c == '"' || c == '\'' || c == '*');
    if first == "yes" || first == "no" {
        first.into()
    } else {
        "unknown".into()
    }
}

fn frame_verdict(answer: &str, expect: &str) -> &'static str {
    if answer != "yes" && answer != "no" {
        "unverified"
    } else if answer == expect {
        "pass"
    } else {
        "fail"
    }
}

fn hold_verdict(verdicts: &[&str]) -> &'static str {
    if verdicts.is_empty() || verdicts.iter().any(|v| *v == "unverified") {
        return "unverified";
    }
    if verdicts.iter().all(|v| *v == "pass") {
        return "pass";
    }
    if verdicts.iter().all(|v| *v == "fail") {
        return "fail";
    }
    "borderline"
}

fn lstrip0(s: &str) -> String {
    let t = s.trim_start_matches('0');
    if t.is_empty() {
        "0".into()
    } else {
        t.into()
    }
}

fn main() {
    let root = skill_root();
    let argv: Vec<String> = env::args().skip(1).collect();
    if argv.iter().any(|a| a == "-h" || a == "--help") {
        print!("usage: hold_vision_eval.py [-h] [--manifest MANIFEST] [--root NAME=DIR]\n                           [--verify] [--shots [SHOTS ...]]\n                           [--answers ANSWERS] [--route NAME=KIND:VALUE]\n                           [--record RECORD] [--out OUT]\n\nAcceptance for #93: hold-list QC on EP-01 restart take frames against the\nlabeled verdicts.\n\noptions:\n  -h, --help            show this help message and exit\n  --manifest MANIFEST\n  --root NAME=DIR       override an image root from the manifest\n  --verify              check every image exists and matches its sha256 first\n  --shots [SHOTS ...]\n  --answers ANSWERS     recorded answers (offline replay)\n  --route NAME=KIND:VALUE\n                        judge route for holds naming judge NAME (see\n                        hold_vision --judge)\n  --record RECORD       write live answers here\n  --out OUT\n");
        return;
    }
    let mut answers = None;
    let mut out = None;
    let mut route_specs: Vec<String> = Vec::new();
    let mut manifest = root
        .join("evals/calibration/board-image-ep01/manifest.json")
        .to_string_lossy()
        .into_owned();
    let mut shots: Vec<String> = vec!["01", "07", "09", "10", "11", "12"]
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    let mut i = 0;
    let mut custom_shots = false;
    while i < argv.len() {
        match argv[i].as_str() {
            "--answers" => {
                i += 1;
                answers = argv.get(i).cloned();
            }
            "--route" => {
                i += 1;
                if let Some(v) = argv.get(i) {
                    route_specs.push(v.clone());
                }
            }
            "--out" => {
                i += 1;
                out = argv.get(i).cloned();
            }
            "--manifest" => {
                i += 1;
                if let Some(v) = argv.get(i) {
                    manifest = v.clone();
                }
            }
            "--shots" => {
                custom_shots = true;
                shots.clear();
                i += 1;
                while i < argv.len() && !argv[i].starts_with('-') {
                    shots.push(argv[i].clone());
                    i += 1;
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    let _ = custom_shots;
    let Some(answers_path) = answers else {
        eprintln!("hold_vision_eval: live LoopbackVlmJudge recording was not compared; pass --answers");
        std::process::exit(2);
    };
    let raw = fs::read_to_string(&answers_path).unwrap_or_else(|e| {
        eprintln!("kubrick.qc.board_vision.BackendUnavailable: cannot load recorded judge answers: {e}");
        std::process::exit(1);
    });
    let recorded = parse_json(&raw).unwrap_or_else(|_| {
        eprintln!("recorded judge answers need an 'answers' object");
        std::process::exit(1);
    });
    let table = recorded.get("answers").cloned().unwrap_or(Json::Object(vec![]));

    let holds_path = root.join("evals/fixtures/ep01/hold-vision/holds.yaml");
    let holds_doc = parse_yaml(&fs::read_to_string(&holds_path).unwrap()).unwrap();
    let hold_rows = holds_doc
        .get("holds")
        .and_then(|v| v.as_array())
        .unwrap_or(&[]);
    let mut holds = Vec::new();
    for row in hold_rows {
        holds.push((
            row.get_str("hold_id").unwrap_or("").to_string(),
            row.get_str("question").unwrap_or("").to_string(),
            row.get_str("expect").unwrap_or("").to_ascii_lowercase(),
            row.get_str("judge").unwrap_or("").to_string(),
        ));
    }
    let mut routes: BTreeMap<String, Json> = BTreeMap::new();
    for spec in &route_specs {
        let Some((name, rest)) = spec.split_once('=') else { continue };
        let Some((kind, value)) = rest.split_once(':') else { continue };
        if kind.trim().eq_ignore_ascii_case("answers") {
            if let Ok(text) = fs::read_to_string(value) {
                if let Ok(doc) = parse_json(&text) {
                    routes.insert(
                        name.trim().to_string(),
                        doc.get("answers").cloned().unwrap_or(Json::Object(vec![])),
                    );
                }
            }
        }
    }
    let man = parse_json(&fs::read_to_string(&manifest).unwrap()).unwrap();
    let shotset: BTreeSet<String> = shots.iter().map(|s| lstrip0(s)).collect();

    let mut grouped: BTreeMap<String, Vec<Json>> = BTreeMap::new();
    if let Some(items) = man.get("items").and_then(|v| v.as_array()) {
        for item in items {
            let id = item.get_str("id").unwrap_or("");
            // frames:v(?P<shot>[0-9]+[A-Z]?)-(?P<take>t[0-9]+)-(?P<pos>mid|end)\.png
            if let Some(rest) = id.strip_prefix("frames:v") {
                let parts: Vec<&str> = rest.split('-').collect();
                if parts.len() == 3 {
                    let shot = parts[0];
                    let take = parts[1];
                    let pospng = parts[2];
                    if let Some(pos) = pospng.strip_suffix(".png") {
                        if (pos == "mid" || pos == "end")
                            && take.starts_with('t')
                            && shotset.contains(&lstrip0(shot))
                        {
                            let mut obj = item.clone();
                            if let Json::Object(pairs) = &mut obj {
                                pairs.push(("pos".into(), Json::Str(pos.into())));
                            }
                            grouped
                                .entry(format!("{shot}-{take}"))
                                .or_default()
                                .push(obj);
                        }
                    }
                }
            }
        }
    }
    for items in grouped.values_mut() {
        items.sort_by_key(|it| if it.get_str("pos") == Some("mid") { 0 } else { 1 });
    }

    let scope_path = root.join("evals/fixtures/ep01/hold-vision/replay-scope.json");
    let scope = parse_json(&fs::read_to_string(scope_path).unwrap()).unwrap();
    let mut requested: Vec<String> = shotset.iter().cloned().collect();
    requested.sort();
    let mut observed: BTreeSet<String> = BTreeSet::new();
    for take in grouped.keys() {
        observed.insert(lstrip0(take.split('-').next().unwrap_or("")));
    }
    let mut expected_takes = BTreeSet::new();
    if let Some(pairs) = scope.as_object() {
        for (take, _) in pairs {
            if shotset.contains(&lstrip0(take.split('-').next().unwrap_or(""))) {
                expected_takes.insert(take.clone());
            }
        }
    }

    let mut rows = Vec::new();
    let mut per_shot: BTreeMap<String, i64> = BTreeMap::new();
    for (take, items) in &grouped {
        let excluded = scope.get(take).cloned().unwrap_or(Json::Object(vec![]));
        let labeled: Vec<_> = holds
            .iter()
            .filter(|(hid, _, _, _)| excluded.get(hid).is_none())
            .filter(|(hid, _, _, _)| {
                items.iter().all(|it| {
                    matches!(
                        it.get("truth").and_then(|t| t.get_str(hid)),
                        Some("yes") | Some("no")
                    )
                })
            })
            .cloned()
            .collect();
        let mut mismatches = Vec::new();
        for (hid, question, expect, judge_name) in &labeled {
            let mut judged = Vec::new();
            for item in items {
                let sha = item.get_str("sha256").unwrap_or("");
                let answer = if !judge_name.is_empty() {
                    match routes.get(judge_name) {
                        Some(route_table) => route_table
                            .get(sha)
                            .and_then(|row| row.get_str(question))
                            .map(parse_answer)
                            .unwrap_or_else(|| "unavailable".into()),
                        None => "unrouted".into(),
                    }
                } else {
                    table
                        .get(sha)
                        .and_then(|row| row.get_str(question))
                        .map(parse_answer)
                        .unwrap_or_else(|| "unavailable".into())
                };
                judged.push(frame_verdict(&answer, expect));
            }
            let verdict = hold_verdict(&judged);
            let mut labeled_frames = Vec::new();
            for item in items {
                let truth = item
                    .get("truth")
                    .and_then(|t| t.get_str(hid))
                    .unwrap_or("");
                labeled_frames.push(frame_verdict(truth, expect));
            }
            let truth = hold_verdict(&labeled_frames);
            if verdict != truth {
                mismatches.push((hid.clone(), verdict.to_string(), truth.to_string()));
            }
        }
        let shot = take.split('-').next().unwrap_or("").to_string();
        *per_shot.entry(shot).or_insert(0) += mismatches.len() as i64;
        let mm = mismatches
            .iter()
            .map(|(h, j, l)| format!("{h}({j}!={l})"))
            .collect::<Vec<_>>()
            .join(", ");
        println!(
            "{take:8} holds {} mismatches {} {mm}",
            labeled.len(),
            mismatches.len()
        );
        let mut notes: Vec<String> = items
            .iter()
            .map(|it| it.get_str("note").unwrap_or("").to_string())
            .collect();
        notes.sort();
        notes.dedup();
        rows.push((take.clone(), labeled.len(), mismatches, notes));
    }
    let ok = per_shot.values().all(|n| *n <= 1);
    let mut per_json = Vec::new();
    for (k, v) in &per_shot {
        per_json.push((k.clone(), Json::Int(*v)));
    }
    let mut excl = Vec::new();
    for take in grouped.keys() {
        excl.push((
            take.clone(),
            scope.get(take).cloned().unwrap_or(Json::Object(vec![])),
        ));
    }
    let completeness = Json::Object(vec![
        (
            "requested_shots".into(),
            Json::Array(requested.into_iter().map(Json::Str).collect()),
        ),
        (
            "observed_shots".into(),
            Json::Array(observed.into_iter().map(Json::Str).collect()),
        ),
        (
            "expected_takes".into(),
            Json::Array(expected_takes.iter().cloned().map(Json::Str).collect()),
        ),
        (
            "observed_takes".into(),
            Json::Array(grouped.keys().cloned().map(Json::Str).collect()),
        ),
        ("excluded_holds".into(), Json::Object(excl)),
        ("errors".into(), Json::Array(vec![])),
    ]);
    let summary_line = Json::Object(vec![
        ("per_shot_mismatches".into(), Json::Object(per_json.clone())),
        ("accept".into(), Json::Bool(ok)),
        ("completeness".into(), completeness.clone()),
    ]);
    println!("{}", dumps(&summary_line));
    if let Some(path) = out {
        let mut take_rows = Vec::new();
        for (take, holds_n, mismatches, notes) in rows {
            take_rows.push(Json::Object(vec![
                ("take".into(), Json::Str(take)),
                ("holds".into(), Json::Int(holds_n as i64)),
                (
                    "mismatches".into(),
                    Json::Array(
                        mismatches
                            .into_iter()
                            .map(|(h, j, l)| {
                                Json::Object(vec![
                                    ("hold_id".into(), Json::Str(h)),
                                    ("judged".into(), Json::Str(j)),
                                    ("labeled".into(), Json::Str(l)),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "notes".into(),
                    Json::Array(notes.into_iter().map(Json::Str).collect()),
                ),
            ]));
        }
        let summary = Json::Object(vec![
            ("judge".into(), Json::Str("recorded".into())),
            ("per_shot_mismatches".into(), Json::Object(per_json)),
            ("accept_within_one_per_shot".into(), Json::Bool(ok)),
            ("takes".into(), Json::Array(take_rows)),
            ("completeness".into(), completeness),
        ]);
        let _ = fs::write(path, dumps_indent(&summary, 2, false) + "\n");
    }
    std::process::exit(if ok { 0 } else { 1 });
}
