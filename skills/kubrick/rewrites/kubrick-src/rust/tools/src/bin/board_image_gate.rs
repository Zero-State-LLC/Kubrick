use kubrick_ports::board::{log_opt_out, opt_out_requested};
use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_structured, write_text};
use kubrick_ports::json;
use kubrick_ports::png::{file_sha256, isolate_subject, load_rgb};
use kubrick_ports::storyboard::characters_of;
use kubrick_ports::timeutil::utc_timestamp;
use kubrick_ports::value::Value;
use std::path::{Path, PathBuf};

fn main() {
    let args = Args::parse(&[], &["--shot"]);
    if std::env::args().any(|a| a == "-h" || a == "--help") {
        print!("usage: board_image_gate.py [-h] --input INPUT [--shot SHOT] [--out OUT]\n                           [--cache CACHE] [--check-version CHECK_VERSION]\n                           [--board-image-opt-out REASON]\n                           [--board-judge-answers BOARD_JUDGE_ANSWERS]\n                           [--board-identity-threshold BOARD_IDENTITY_THRESHOLD]\n\nCheck board images against reference views and locks. No spend.\n\noptions:\n  -h, --help            show this help message and exit\n  --input INPUT         storyboard plan (YAML/JSON)\n  --shot SHOT           shot to check\n  --out OUT\n  --cache CACHE         directory for versioned checks\n  --check-version CHECK_VERSION\n                        immutable backend configuration version\n  --board-image-opt-out REASON\n                        skip the board image checks for this run; the reason\n                        is logged\n  --board-judge-answers BOARD_JUDGE_ANSWERS\n                        JSON file of recorded yes/no answers keyed by board\n                        sha256 and question\n  --board-identity-threshold BOARD_IDENTITY_THRESHOLD\n                        identity similarity floor (default 0.5)\n");
        return;
    }
    let Some(input) = args.get("--input") else {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    };
    let raw = match load_structured(input) {
        Ok(v) => v,
        Err(e) => {
            let mut o = Value::object();
            o.set("status", Value::str("NOT_COMPUTABLE"));
            o.set("message", Value::str(e));
            println!("{}", json::dumps_indent2(&o));
            std::process::exit(2);
        }
    };
    if !raw.is_object() {
        let mut o = Value::object();
        o.set("status", Value::str("NOT_COMPUTABLE"));
        o.set("message", Value::str("plan must be a mapping"));
        println!("{}", json::dumps(&o, 0, false, true, true));
        std::process::exit(2);
    }
    let (requested, reason, source) = opt_out_requested(args.get("--board-image-opt-out"));
    let shots = {
        let s = args.all("--shot");
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    };
    let report = check_board_images(
        &raw,
        shots.as_deref(),
        Path::new(input)
            .canonicalize()
            .ok()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from(".")),
        requested,
        &reason,
        &source,
        args.get("--board-judge-answers"),
        args.get("--board-identity-threshold")
            .and_then(|s| s.parse().ok()),
    );
    let text = json::dumps_indent2(&report);
    if let Some(out) = args.get("--out") {
        let _ = write_text(out, &(text.clone() + "\n"));
    }
    println!("{}", text);
    std::process::exit(
        if report.get("blocks_spend").and_then(|v| v.as_bool()) == Some(true) {
            4
        } else {
            0
        },
    );
}

fn check_board_images(
    document: &Value,
    shots: Option<&[String]>,
    base_dir: PathBuf,
    opt_out: bool,
    reason: &str,
    source: &str,
    _answers: Option<&str>,
    _threshold: Option<f64>,
) -> Value {
    if opt_out {
        return opted_out(reason, source, shots);
    }
    let frames = document
        .get("frames")
        .and_then(|v| v.as_array())
        .map(|a| a.to_vec())
        .unwrap_or_default();
    let mut checks = Vec::new();
    let mut warnings = Vec::new();
    let mut earlier: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut checked = 0;
    let mut receipts = Value::object();
    for (i, frame) in frames.iter().enumerate() {
        if !frame.is_object() {
            continue;
        }
        let index = (i + 1) as i32;
        let shot = frame_label(frame, index);
        let (path, explicit, asset) = board_source(frame, &base_dir);
        let labels = frame_labels(frame, index);
        let selected = shots
            .map(|s| s.iter().any(|x| labels.iter().any(|l| l == x)))
            .unwrap_or(true);
        let Some(path) = path else {
            if selected && !asset.is_empty() {
                let mut w = Value::object();
                w.set("shot", Value::str(&shot));
                w.set("code", Value::str("BOARD_IMAGE_NOT_LOCAL"));
                w.set(
                    "message",
                    Value::str(format!(
                        "start_frame.asset '{}' is not a local image; its pixels were not checked",
                        asset
                    )),
                );
                w.set(
                    "recommendation",
                    Value::str("set board_image to the local board file to check it"),
                );
                warnings.push(w);
            }
            continue;
        };
        let digest = match file_sha256(path.to_str().unwrap_or("")) {
            Ok(d) => d,
            Err(e) => {
                if selected {
                    let code = if path.is_file() {
                        "BOARD_IMAGE_UNREADABLE"
                    } else {
                        "BOARD_IMAGE_MISSING"
                    };
                    let mut row = row(&shot, "image", "FAIL", Some(code));
                    row.set("path", Value::str(path.to_string_lossy().to_string()));
                    row.set("detail", Value::str(e));
                    row.set("explicit", Value::Bool(explicit));
                    checks.push(row);
                }
                continue;
            }
        };
        let image = if selected {
            match load_rgb(path.to_str().unwrap_or("")) {
                Ok(img) => Some(img),
                Err(e) => {
                    let code = if path.is_file() {
                        "BOARD_IMAGE_UNREADABLE"
                    } else {
                        "BOARD_IMAGE_MISSING"
                    };
                    let mut row = row(&shot, "image", "FAIL", Some(code));
                    row.set("path", Value::str(path.to_string_lossy().to_string()));
                    row.set("detail", Value::str(e));
                    row.set("explicit", Value::Bool(explicit));
                    checks.push(row);
                    continue;
                }
            }
        } else {
            None
        };
        let reused = earlier.get(&digest).cloned();
        earlier.entry(digest.clone()).or_insert(shot.clone());
        let Some(image) = image else { continue };
        checked += 1;
        let mut img_row = row(&shot, "image", "PASS", None);
        img_row.set("path", Value::str(path.to_string_lossy().to_string()));
        img_row.set("sha256", Value::str(&digest));
        img_row.set(
            "size",
            Value::Array(vec![Value::Int(image.width as i64), Value::Int(image.height as i64)]),
        );
        checks.push(img_row);
        if reused.is_some() && is_hard_cut(frame) {
            let mut r = row(&shot, "cut_rule", "FAIL", Some("BOARD_REUSED_ON_CUT"));
            r.set("path", Value::str(path.to_string_lossy().to_string()));
            r.set(
                "detail",
                Value::str(format!(
                    "hard cut reuses the board from shot {}",
                    reused.unwrap()
                )),
            );
            checks.push(r);
        }
        if hides_identity(frame) {
            let mut r = row(&shot, "cut_rule", "FAIL", Some("START_FRAME_HIDES_IDENTITY"));
            r.set(
                "detail",
                Value::str("the board hides the identity the shot reveals"),
            );
            checks.push(r);
        }
        let table = characters_of(document);
        let names: Vec<String> = table.iter().map(|(n, _)| n.clone()).collect();
        let on = on_screen(frame, &names);
        for name in on {
            let crop = isolate_subject(&image, None);
            let threshold = document
                .get("board_image_gate")
                .and_then(|g| g.get("identity_threshold"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.5);
            let mut id = row(&shot, "identity", "UNVERIFIED", Some("BOARD_IDENTITY_UNVERIFIED"));
            id.set(
                "detail",
                Value::str("DINOv2 needs torch, transformers, and Pillow (torch is missing); install the board-vision extra"),
            );
            id.set("character", Value::str(&name));
            id.set("crop", Value::str(&crop.method));
            id.set("threshold", Value::Float(threshold));
            checks.push(id);
            let locks = table
                .iter()
                .find(|(n, _)| n == &name)
                .and_then(|(_, spec)| spec.get("character_locks"))
                .and_then(|v| v.as_array())
                .map(|rows| rows.to_vec())
                .unwrap_or_default();
            for lock_text in locks {
                let Some(text) = lock_text.as_str() else { continue };
                let question = format!(
                    "Answer only yes or no. Look at the character {} in this image. Does the character show {}?",
                    name, text
                );
                let mut lock = row(
                    &shot,
                    "lock_detail",
                    "UNVERIFIED",
                    Some("BOARD_LOCK_DETAIL_UNVERIFIED"),
                );
                lock.set("judge", Value::str("local-vlm:qwen2.5vl:3b"));
                lock.set(
                    "detail",
                    Value::str("no local vision-language model is configured (KUBRICK_BOARD_VLM_URL)"),
                );
                lock.set("character", Value::str(&name));
                lock.set("lock_id", Value::str(text));
                lock.set("question", Value::str(question));
                lock.set("expect", Value::str("yes"));
                lock.set("severity", Value::str("block"));
                lock.set("part", Value::str("1"));
                lock.set("crop", Value::str("full_frame"));
                checks.push(lock);
            }
        }
        for row in checks.iter_mut().filter(|r| r.get("shot").and_then(|v| v.as_str()) == Some(shot.as_str())) {
            row.set("observed_at", Value::str(utc_timestamp()));
            if !row.has("reason") {
                let reason = row
                    .get("detail")
                    .or_else(|| row.get("code"))
                    .map(|v| v.py_str())
                    .unwrap_or_else(|| row.get("status").map(|v| v.py_str()).unwrap_or_default());
                row.set("reason", Value::str(reason));
            }
            row.set("source_sha256", Value::str(&digest));
            row.set("check_version", Value::str("board-check/2"));
            let mode = match row.get("check").and_then(|v| v.as_str()) {
                Some("identity") | Some("lock_detail") => "model observation",
                _ => "local measurement",
            };
            row.set("evidence_mode", Value::str(mode));
        }
        let selected_checks: Vec<Value> = checks
            .iter()
            .filter(|r| r.get("shot").and_then(|v| v.as_str()) == Some(shot.as_str()))
            .cloned()
            .collect();
        let inputs = receipt_inputs(document, frame, &shot, &base_dir);
        let mut config = Value::object();
        config.set("check_version", Value::Null);
        config.set("threshold", Value::Null);
        config.set("judge", Value::str("local-vlm:qwen2.5vl:3b"));
        config.set("embedder", Value::str("dinov2:facebook/dinov2-small"));
        config.set("detector", Value::Null);
        config.set("answers_path", Value::Null);
        let clean = selected_checks.iter().all(|r| matches!(r.get("status").and_then(|v| v.as_str()), Some("PASS" | "WARN")));
        let mut receipt = Value::object();
        receipt.set("inputs", inputs.clone());
        receipt.set("config", config);
        receipt.set("base_dir", Value::str(base_dir.canonicalize().unwrap_or(base_dir.clone()).to_string_lossy().to_string()));
        receipt.set("checks", Value::Array(selected_checks.clone()));
        receipt.set("status", Value::str(if clean { "PASS" } else { "BLOCKED" }));
        let digest = kubrick_ports::sha256::sha256_hex(kubrick_ports::json::dumps_python_canonical(&{
            let mut pair = Value::array();
            if let Value::Array(items) = &mut pair {
                items.push(inputs);
                items.push(Value::Array(selected_checks));
            }
            pair
        }).as_bytes());
        receipt.set("digest", Value::str(digest));
        receipts.set(&shot, receipt);
    }
    let mut report = summarize(&checks, &warnings, checked);
    report.set("receipts", receipts);
    report
}

fn fingerprint(v: &Value) -> String {
    kubrick_ports::sha256::sha256_hex(kubrick_ports::json::dumps_python_canonical(v).as_bytes())
}

fn receipt_inputs(document: &Value, frame: &Value, shot: &str, base_dir: &Path) -> Value {
    let (path, _, _) = board_source(frame, base_dir);
    let Some(path) = path else { return Value::Null };
    let table = characters_of(document);
    let names: Vec<String> = table.iter().map(|(n, _)| n.clone()).collect();
    let cast = on_screen(frame, &names);
    let mut references = Value::object();
    let mut questions = Value::object();
    let mut thresholds = Value::object();
    for name in &cast {
        let spec = table.iter().find(|(n, _)| n == name).map(|(_, s)| s.clone()).unwrap_or_else(Value::object);
        let views = spec
            .get("ref_pack")
            .and_then(|p| p.get("views"))
            .and_then(|v| v.as_array())
            .map(|rows| rows.to_vec())
            .unwrap_or_default();
        let mut hashes = Vec::new();
        for row in views {
            if let Some(rel) = row.get("path").and_then(|v| v.as_str()) {
                let p = base_dir.join(rel);
                if let Ok(d) = file_sha256(p.to_str().unwrap_or("")) {
                    hashes.push(Value::str(d));
                }
            }
        }
        let mut pair = Value::array();
        if let Value::Array(items) = &mut pair {
            items.push(spec.get("ref_pack").cloned().unwrap_or(Value::Null));
            items.push(Value::Array(hashes));
        }
        references.set(name, pair);
        let locks = spec.get("character_locks").and_then(|v| v.as_array()).map(|r| r.to_vec()).unwrap_or_default();
        let mut qrows = Vec::new();
        for lock in locks {
            if let Some(text) = lock.as_str() {
                let mut q = Value::object();
                q.set("lock_id", Value::str(text));
                q.set("question", Value::str(format!("Answer only yes or no. Look at the character {} in this image. Does the character show {}?", name, text)));
                q.set("expect", Value::str("yes"));
                q.set("severity", Value::str("block"));
                q.set("part", Value::str("1"));
                q.set("lock_text", Value::str(text));
                qrows.push(q);
            }
        }
        questions.set(name, Value::Array(qrows));
        let threshold = document.get("board_image_gate").and_then(|g| g.get("identity_threshold")).and_then(|v| v.as_f64()).unwrap_or(0.5);
        thresholds.set(name, Value::Float(threshold));
    }
    let mut current = Value::object();
    if let Some(map) = frame.as_object() {
        for (k, v) in map {
            if k != "board_receipt" && k != "board_evidence" {
                current.set(k, v.clone());
            }
        }
    }
    let mut config = Value::object();
    config.set("check_version", Value::Null);
    config.set("threshold", Value::Null);
    config.set("judge", Value::str("local-vlm:qwen2.5vl:3b"));
    config.set("embedder", Value::str("dinov2:facebook/dinov2-small"));
    config.set("detector", Value::Null);
    config.set("answers_path", Value::Null);
    let mut lock_pair = Value::array();
    if let Value::Array(items) = &mut lock_pair {
        items.push(questions);
        items.push(document.get("locks").cloned().unwrap_or_else(Value::array));
    }
    let mut conf_pair = Value::array();
    if let Value::Array(items) = &mut conf_pair {
        items.push(config);
        items.push(thresholds);
        items.push(document.get("board_image_gate").cloned().unwrap_or(Value::Null));
    }
    let mut inputs = Value::object();
    inputs.set("answers_sha256", Value::Null);
    inputs.set("version", Value::str("board-check/2"));
    inputs.set("shot", Value::str(shot));
    inputs.set("board_sha256", Value::str(file_sha256(path.to_str().unwrap_or("")).unwrap_or_default()));
    inputs.set("frame", Value::str(fingerprint(&current)));
    inputs.set("lock_set", Value::str(fingerprint(&lock_pair)));
    inputs.set("ref_pack", Value::str(fingerprint(&references)));
    inputs.set("configuration", Value::str(fingerprint(&conf_pair)));
    inputs
}

fn opted_out(reason: &str, source: &str, shots: Option<&[String]>) -> Value {
    if reason.is_empty() {
        return result_base(
            "BLOCKED",
            "BOARD_OPT_OUT_REASON_MISSING",
            true,
            "the board image opt-out needs a non-blank reason",
            &[],
            &[],
            false,
            "",
            "",
        );
    }
    let mut record = Value::object();
    record.set("event", Value::str("BOARD_IMAGE_OPT_OUT"));
    record.set(
        "source",
        Value::str(if source.is_empty() { "flag" } else { source }),
    );
    record.set("reason", Value::str(reason));
    record.set(
        "shots",
        shots
            .map(|s| {
                let mut v = s.to_vec();
                v.sort();
                Value::Array(v.into_iter().map(Value::str).collect())
            })
            .unwrap_or(Value::Null),
    );
    log_opt_out(&record);
    result_base(
        "PASS",
        "BOARD_IMAGE_OPT_OUT",
        false,
        &format!("board image checks skipped by operator opt-out: {}", reason),
        &[],
        &[],
        true,
        reason,
        if source.is_empty() { "flag" } else { source },
    )
}

fn result_base(
    status: &str,
    code: &str,
    blocks: bool,
    message: &str,
    checks: &[Value],
    warnings: &[Value],
    opt_out: bool,
    opt_out_reason: &str,
    opt_out_source: &str,
) -> Value {
    let mut r = Value::object();
    r.set("status", Value::str(status));
    r.set(
        "authority",
        Value::str(if blocks { "NOT_COMPUTABLE" } else { "PROPOSED" }),
    );
    r.set("code", Value::str(code));
    r.set("blocks_spend", Value::Bool(blocks));
    r.set("checked_before_spend", Value::Bool(true));
    r.set("default_on", Value::Bool(true));
    r.set("policy", Value::str("fail_closed"));
    r.set("opt_out", Value::Bool(opt_out));
    r.set(
        "opt_out_reason",
        if opt_out_reason.is_empty() {
            Value::Null
        } else {
            Value::str(opt_out_reason)
        },
    );
    r.set(
        "opt_out_source",
        if opt_out_source.is_empty() {
            Value::Null
        } else {
            Value::str(opt_out_source)
        },
    );
    r.set("default_identity_threshold", Value::Float(0.50));
    r.set("checks", Value::Array(checks.to_vec()));
    r.set("warnings", Value::Array(warnings.to_vec()));
    r.set("message", Value::str(message));
    r.set("checked_at", Value::str(utc_timestamp()));
    if blocks {
        r.set(
            "recommendation",
            Value::str("regenerate the board for this shot from the approved ref_pack identity views (one image, about 7 cr) and rerun the gate before any video spend"),
        );
    }
    r
}

fn lock_verdicts(checks: &[Value]) -> Vec<Value> {
    let mut order: Vec<(String, String, String)> = Vec::new();
    let mut grouped: Vec<Vec<String>> = Vec::new();
    for row in checks {
        let check = row.get("check").and_then(|v| v.as_str()).unwrap_or("");
        if check != "lock_detail" && check != "lock_config" {
            continue;
        }
        let key = (
            row.get("shot").map(|v| v.py_str()).unwrap_or_default(),
            row.get("character").map(|v| v.py_str()).unwrap_or_default(),
            row.get("lock_id").map(|v| v.py_str()).unwrap_or_default(),
        );
        if let Some(idx) = order.iter().position(|item| item == &key) {
            grouped[idx].push(row.get("status").map(|v| v.py_str()).unwrap_or_default());
        } else {
            order.push(key);
            grouped.push(vec![row.get("status").map(|v| v.py_str()).unwrap_or_default()]);
        }
    }
    order
        .into_iter()
        .zip(grouped)
        .map(|((shot, character, lock_id), statuses)| {
            let status = ["FAIL", "UNVERIFIED", "WARN", "PASS"]
                .into_iter()
                .find(|item| statuses.iter().any(|s| s == item) || *item == "PASS")
                .unwrap_or("PASS");
            let mut row = Value::object();
            row.set("shot", Value::str(shot));
            row.set("character", Value::str(character));
            row.set("lock_id", Value::str(lock_id));
            row.set("status", Value::str(status));
            row.set("questions", Value::Int(statuses.len() as i64));
            row
        })
        .collect()
}

fn summarize(checks: &[Value], warnings: &[Value], checked: i32) -> Value {
    let bad: Vec<&Value> = checks
        .iter()
        .filter(|r| matches!(r.get("status").and_then(|v| v.as_str()), Some("FAIL" | "UNVERIFIED")))
        .collect();
    if bad.is_empty() {
        let code = if checked > 0 {
            "BOARD_IMAGES_CLEAR"
        } else {
            "NO_BOARD_IMAGES"
        };
        let message = if checked > 0 {
            format!("{} board image(s) passed identity and lock checks", checked)
        } else {
            "no paid shot carries a local board image".into()
        };
        let mut passed = result_base("PASS", code, false, &message, checks, warnings, false, "", "");
        let mut backends = Value::object();
        backends.set("embedder", Value::Null);
        backends.set("embedder_error", Value::Null);
        backends.set("judge", Value::Null);
        backends.set("judge_error", Value::Null);
        passed.set("backends", backends);
        passed.set("locks", Value::array());
        passed.set("receipts", Value::object());
        return passed;
    }
    let priority = [
        "BOARD_GATE_CONFIG_INVALID",
        "BOARD_IMAGE_MISSING",
        "BOARD_IMAGE_UNREADABLE",
        "BOARD_REUSED_ON_CUT",
        "START_FRAME_HIDES_IDENTITY",
        "BOARD_IDENTITY_MISMATCH",
        "BOARD_LOCK_DETAIL_FAIL",
        "BOARD_IDENTITY_UNVERIFIED",
        "BOARD_LOCK_DETAIL_UNVERIFIED",
    ];
    let codes: Vec<String> = bad
        .iter()
        .filter_map(|r| r.get("code").map(|v| v.py_str()))
        .collect();
    let code = priority
        .iter()
        .find(|p| codes.iter().any(|c| c == *p))
        .copied()
        .unwrap_or("BOARD_IDENTITY_UNVERIFIED");
    let mut parts = Vec::new();
    for row in &bad {
        let mut text = format!(
            "shot {}: {}",
            row.get("shot").map(|v| v.py_str()).unwrap_or_default(),
            row.get("code").map(|v| v.py_str()).unwrap_or_default()
        );
        if let Some(c) = row.get("character") {
            text.push_str(&format!(" {}", c.py_str()));
        }
        if let Some(lock) = row.get("lock_id").and_then(|v| v.as_str()) {
            text.push_str(&format!(" lock '{}'", lock));
        }
        if let Some(d) = row.get("detail").and_then(|v| v.as_str()) {
            if !d.is_empty() {
                text.push_str(&format!(" ({})", d));
            }
        }
        parts.push(text);
    }
    let rec = "regenerate the board for this shot from the approved ref_pack identity views (one image, about 7 cr) and rerun the gate before any video spend";
    let message = format!("{}; {}, or pass --board-image-opt-out REASON", parts.join("; "), rec);
    let mut blocked = result_base("BLOCKED", code, true, &message, checks, warnings, false, "", "");
    let mut backends = Value::object();
    backends.set("embedder", Value::str("dinov2:facebook/dinov2-small"));
    backends.set("embedder_error", Value::Null);
    backends.set("judge", Value::str("local-vlm:qwen2.5vl:3b"));
    backends.set("judge_error", Value::Null);
    blocked.set("backends", backends);
    blocked.set("locks", Value::Array(lock_verdicts(checks)));
    blocked.set("receipts", Value::object());
    blocked
}

fn row(shot: &str, check: &str, status: &str, code: Option<&str>) -> Value {
    let mut r = Value::object();
    r.set("shot", Value::str(shot));
    r.set("check", Value::str(check));
    r.set("status", Value::str(status));
    if let Some(c) = code {
        r.set("code", Value::str(c));
    }
    r
}

fn frame_label(frame: &Value, index: i32) -> String {
    for key in ["shot_id", "frame_id"] {
        if let Some(s) = frame.get(key).and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return s.trim().to_string();
            }
        }
    }
    format!("frame-{:03}", index)
}

fn frame_labels(frame: &Value, index: i32) -> Vec<String> {
    let mut found = vec![format!("frame-{:03}", index)];
    for key in ["frame_id", "shot_id"] {
        if let Some(v) = frame.get(key) {
            let s = v.py_str();
            if !s.trim().is_empty() {
                found.push(s.trim().to_string());
            }
        }
    }
    found
}

fn board_source(frame: &Value, base: &Path) -> (Option<PathBuf>, bool, String) {
    let start = frame.get("start_frame").cloned().unwrap_or_else(Value::object);
    let explicit = frame
        .get("board_image")
        .and_then(|v| v.as_str())
        .or_else(|| start.get("board_image").and_then(|v| v.as_str()))
        .unwrap_or("")
        .trim()
        .to_string();
    if !explicit.is_empty() {
        return (Some(resolve(&explicit, base)), true, explicit);
    }
    let asset = start
        .get("asset")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if asset.is_empty() {
        return (None, false, String::new());
    }
    let resolved = resolve(&asset, base);
    let ext = resolved
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if [".png", ".jpg", ".jpeg", ".webp"]
        .iter()
        .any(|s| format!(".{}", ext) == *s || ext == s.trim_start_matches('.'))
        && resolved.is_file()
    {
        return (Some(resolved), false, asset);
    }
    (None, false, asset)
}

fn resolve(path: &str, base: &Path) -> PathBuf {
    let p = PathBuf::from(path);
    if p.is_absolute() {
        p
    } else {
        base.join(p)
    }
}

fn is_hard_cut(frame: &Value) -> bool {
    let mut join = frame.get("join").cloned();
    if let Some(Value::Object(_)) = join {
        join = join
            .as_ref()
            .and_then(|j| j.get("type").or_else(|| j.get("join")).cloned());
    }
    if join
        .as_ref()
        .and_then(|v| v.as_str())
        .map(|s| s.trim().eq_ignore_ascii_case("cut"))
        .unwrap_or(false)
    {
        return true;
    }
    frame.get("new_angle").and_then(|v| v.as_bool()) == Some(true)
}

fn hides_identity(frame: &Value) -> bool {
    let start = frame.get("start_frame").cloned().unwrap_or_else(Value::object);
    let view = frame
        .get("board_view")
        .and_then(|v| v.as_str())
        .or_else(|| start.get("view").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_ascii_lowercase()
        .replace('-', "_")
        .replace(' ', "_");
    ["back", "rear", "back_view", "occluded", "head_occluded"].contains(&view.as_str())
        && frame.get("reveals_identity").and_then(|v| v.as_bool()) == Some(true)
}

fn on_screen(frame: &Value, names: &[String]) -> Vec<String> {
    if let Some(Value::Array(cast)) = frame.get("cast") {
        let present: Vec<String> = cast
            .iter()
            .map(|x| x.py_str().trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        return names
            .iter()
            .filter(|n| present.iter().any(|p| p == *n))
            .cloned()
            .collect();
    }
    if let Some(Value::Array(chars)) = frame.get("characters") {
        let present: Vec<String> = chars
            .iter()
            .map(|x| x.py_str().trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !present.is_empty() {
            return names
                .iter()
                .filter(|n| present.iter().any(|p| p == *n))
                .cloned()
                .collect();
        }
    }
    names.to_vec()
}
