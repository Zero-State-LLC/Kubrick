// Port of tools/board_calibration/judge_eval.py
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::collections::BTreeMap;
use std::env;
use std::fs;

fn report(data: &Json) -> String {
    let mut stats: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    if let Some(rows) = data.get("rows").and_then(|v| v.as_array()) {
        for row in rows {
            let truth = row.get("truth").cloned().unwrap_or(Json::Object(vec![]));
            let answers = row.get("answers").cloned().unwrap_or(Json::Object(vec![]));
            if let Some(pairs) = truth.as_object() {
                for (key, tval) in pairs {
                    let truth_s = tval.as_str().unwrap_or("");
                    if !stats.contains_key(key) {
                        order.push(key.clone());
                        stats.insert(key.clone(), BTreeMap::new());
                    }
                    let s = stats.get_mut(key).unwrap();
                    *s.entry("n".into()).or_insert(0) += 1;
                    let answer = answers.get_str(key).unwrap_or("");
                    if answer != "yes" && answer != "no" {
                        *s.entry("unknown".into()).or_insert(0) += 1;
                    }
                    if answer == truth_s {
                        *s.entry("ok".into()).or_insert(0) += 1;
                    }
                    *s.entry(format!("truth_{truth_s}")).or_insert(0) += 1;
                    if answer == truth_s {
                        *s.entry(format!("ok_{truth_s}")).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    let mut lines = vec![format!(
        "{:18} {:>3} {:>5} {:>4}  truth=yes  truth=no",
        "question", "n", "acc", "unk"
    )];
    let mut total: BTreeMap<String, i64> = BTreeMap::new();
    for key in order {
        let s = stats.get(&key).unwrap();
        let n = *s.get("n").unwrap_or(&0);
        let ok = *s.get("ok").unwrap_or(&0);
        let unk = *s.get("unknown").unwrap_or(&0);
        let ty = *s.get("truth_yes").unwrap_or(&0);
        let tn = *s.get("truth_no").unwrap_or(&0);
        let yes = if ty > 0 {
            format!("{}/{}", s.get("ok_yes").unwrap_or(&0), ty)
        } else {
            "-".into()
        };
        let no = if tn > 0 {
            format!("{}/{}", s.get("ok_no").unwrap_or(&0), tn)
        } else {
            "-".into()
        };
        let acc = if n > 0 { ok as f64 / n as f64 } else { 0.0 };
        lines.push(format!(
            "{key:18} {n:3} {acc:.2} {unk:4}  {yes:>9}  {no:>8}"
        ));
        for (k, v) in s {
            *total.entry(k.clone()).or_insert(0) += *v;
        }
    }
    let tn = *total.get("n").unwrap_or(&0);
    if tn > 0 {
        let ok = *total.get("ok").unwrap_or(&0);
        let unk = *total.get("unknown").unwrap_or(&0);
        lines.push(format!(
            "all {tn} acc {:.2} unknown {unk}",
            ok as f64 / tn as f64
        ));
    }
    lines.join("\n")
}

fn main() {
    let argv: Vec<String> = env::args().skip(1).collect();
    let mut report_path = None;
    let mut out = None;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--report" => {
                i += 1;
                report_path = argv.get(i).cloned();
            }
            "--out" => {
                i += 1;
                out = argv.get(i).cloned();
            }
            _ => {}
        }
        i += 1;
    }
    if let Some(path) = report_path {
        let text = fs::read_to_string(&path).unwrap_or_else(|_| {
            eprintln!(
                "FileNotFoundError: [Errno 2] No such file or directory: '{path}'"
            );
            std::process::exit(1);
        });
        let data = parse_json(&text).unwrap_or(Json::Null);
        println!("{}", report(&data));
        return;
    }
    if out.is_none() {
        eprintln!("judge_eval.py: error: --out is required unless --report is given");
        std::process::exit(2);
    }
    eprintln!(
        "judge_eval: live LoopbackVlmJudge scoring is not executed by this port; use --report for offline results"
    );
    std::process::exit(2);
}
