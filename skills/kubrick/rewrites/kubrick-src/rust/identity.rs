// Port of tools/board_calibration/identity.py (CLI and --report; no DINOv2/OWLv2).
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::env;
use std::fs;

const THRESHOLDS: [f64; 6] = [0.5, 0.6, 0.7, 0.75, 0.8, 0.85];

fn median(values: &[f64]) -> f64 {
    let n = values.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    }
}

fn auc(pos: &[f64], neg: &[f64]) -> f64 {
    let mut pairs = 0.0;
    for p in pos {
        for n in neg {
            if p > n {
                pairs += 1.0;
            } else if (p - n).abs() < 1e-12 {
                pairs += 0.5;
            }
        }
    }
    pairs / (pos.len() as f64 * neg.len() as f64)
}

fn score_of(row: &Json, mode: &str) -> Option<f64> {
    match row.get(mode) {
        Some(Json::Float(n)) => Some(*n),
        Some(Json::Int(n)) => Some(*n as f64),
        _ => None,
    }
}

fn report(rows: &[Json]) -> String {
    let mut lines = Vec::new();
    for mode in ["auto", "full", "person", "head"] {
        let mut by: Vec<(&str, Vec<f64>)> = vec![
            ("keep", vec![]),
            ("drift", vec![]),
            ("alt", vec![]),
            ("na", vec![]),
            ("offmodel", vec![]),
        ];
        for row in rows {
            let ident = row.get_str("identity").unwrap_or("");
            let kind = row.get_str("kind").unwrap_or("");
            let Some(score) = score_of(row, mode) else { continue };
            if ident == "offmodel" {
                by[4].1.push(score);
            } else if matches!(kind, "board" | "frame") {
                if let Some(slot) = by.iter_mut().find(|(l, _)| *l == ident) {
                    slot.1.push(score);
                }
            }
        }
        for (_, vals) in &mut by {
            vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
        }
        if by[0].1.is_empty() || by[1].1.is_empty() {
            continue;
        }
        lines.push(format!("\n== crop={mode}"));
        for (label, values) in &by {
            if values.is_empty() {
                continue;
            }
            lines.push(format!(
                " {label:8} n={} min={:.3} med={:.3} max={:.3}",
                values.len(),
                values[0],
                median(values),
                values[values.len() - 1]
            ));
        }
        lines.push(format!(
            " AUC(keep>drift)={:.3}",
            auc(&by[0].1, &by[1].1)
        ));
        lines.push("  thr   drift blocked   keep blocked   offmodel blocked".into());
        for thr in THRESHOLDS {
            let db = by[1].1.iter().filter(|v| **v < thr).count();
            let kb = by[0].1.iter().filter(|v| **v < thr).count();
            let ob = by[4].1.iter().filter(|v| **v < thr).count();
            lines.push(format!(
                "  {thr:.2}  {db:3}/{}         {kb:3}/{}        {ob:3}/{}",
                by[1].1.len(),
                by[0].1.len(),
                by[4].1.len()
            ));
        }
    }
    lines.join("\n")
}

fn main() {
    let argv: Vec<String> = env::args().skip(1).collect();
    let mut report_path = None;
    let mut out = None;
    let mut detect = false;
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
            "--detect" => detect = true,
            _ => {}
        }
        i += 1;
    }
    if let Some(path) = report_path {
        let text = fs::read_to_string(&path).unwrap_or_else(|_| {
            eprintln!("FileNotFoundError: [Errno 2] No such file or directory: '{path}'");
            std::process::exit(1);
        });
        let data = parse_json(&text).unwrap_or(Json::Array(vec![]));
        let rows = data.as_array().unwrap_or(&[]);
        println!("{}", report(rows));
        return;
    }
    if out.is_none() {
        eprintln!("identity.py: error: --out is required unless --report is given");
        std::process::exit(2);
    }
    let _ = detect;
    eprintln!(
        "identity: DINOv2/OWLv2 scoring cannot run in this Rust port (no torch, Pillow, or transformers weights)"
    );
    std::process::exit(1);
}
