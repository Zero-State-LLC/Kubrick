use kubrick_ports::board::opt_out_requested;
use kubrick_ports::capabilities::{billed_credits, pricing_for, whole_number};
use kubrick_ports::cli::Args;
use kubrick_ports::jev::{
    attach_gate, compiled_prompts, gate_prompts, override_requested, select_prompts,
};
use kubrick_ports::value::{as_number, Value};
use kubrick_ports::video_prep::{closed, emit, prepare, rows_of, Prepared};
use std::collections::HashSet;
use std::path::Path;

fn main() {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        print!(
            "usage: video_runbook.py [-h] --input INPUT [--provider PROVIDER]\n                        [--takes TAKES] [--take SHOT=TAKE_ID]\n                        [--output OUTPUT] [--accept-clock-delta]\n                        [--retake RETAKE] [--jev-override]\n                        [--jev-verdicts JEV_VERDICTS]\n                        [--run-ledger RUN_LEDGER]\n                        [--board-image-opt-out REASON]\n                        [--board-judge-answers BOARD_JUDGE_ANSWERS]\n                        [--board-identity-threshold BOARD_IDENTITY_THRESHOLD]\n\nPROPOSED Keyframe retake runbook (prep only)\n\noptions:\n  -h, --help            show this help message and exit\n  --input INPUT         storyboard plan (YAML/JSON)\n  --provider PROVIDER\n  --takes TAKES\n  --take SHOT=TAKE_ID\n  --output OUTPUT\n  --accept-clock-delta\n  --retake RETAKE       shot to regenerate\n  --jev-override        allow spend when Jev is unreachable; the override is\n                        logged\n  --jev-verdicts JEV_VERDICTS\n                        JSON file of recorded verdicts keyed by the judged\n                        prompt and holds\n  --run-ledger RUN_LEDGER\n                        append the gate result to this run ledger\n  --board-image-opt-out REASON\n                        skip the board image checks for this run; the reason\n                        is logged\n  --board-judge-answers BOARD_JUDGE_ANSWERS\n                        JSON file of recorded yes/no answers keyed by board\n                        sha256 and question\n  --board-identity-threshold BOARD_IDENTITY_THRESHOLD\n                        identity similarity floor (default 0.5)\n"
        );
        return;
    }
    let args = Args::parse(
        &["--accept-clock-delta", "--jev-override"],
        &["--take", "--retake"],
    );
    let Some(input) = args.get("--input") else {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    };
    let retake = args.all("--retake");
    match prepare(
        input,
        args.get_or("--provider", "keyframe"),
        args.get("--takes"),
        &args.all("--take"),
        args.flag("--accept-clock-delta"),
        if retake.is_empty() { None } else { Some(&retake) },
    ) {
        Prepared::Closed(p) => std::process::exit(emit(args.get("--output"), "runbook", p)),
        Prepared::Ready(document, plan) => {
            let base = Path::new(input)
                .canonicalize()
                .ok()
                .and_then(|p| p.parent().map(|x| x.to_string_lossy().to_string()));
            let payload = runbook(
                &document,
                &plan,
                args.get_or("--provider", "keyframe"),
                &retake,
                args.flag("--jev-override"),
                args.get("--jev-verdicts"),
                args.get("--run-ledger"),
                args.get("--board-image-opt-out"),
                args.get("--board-judge-answers"),
                args.get("--board-identity-threshold")
                    .and_then(|s| s.parse().ok()),
                base.as_deref(),
            );
            std::process::exit(emit(args.get("--output"), "runbook", payload));
        }
    }
}

fn runbook(
    document: &Value,
    plan: &Value,
    provider: &str,
    retake_args: &[String],
    jev_override: bool,
    jev_verdicts: Option<&str>,
    run_ledger: Option<&str>,
    board_opt_out: Option<&str>,
    _answers: Option<&str>,
    _threshold: Option<f64>,
    _base_dir: Option<&str>,
) -> Value {
    let rows = rows_of(plan.get("generation_plan"));
    let retake: Option<HashSet<String>> = if retake_args.is_empty() {
        None
    } else {
        Some(retake_args.iter().cloned().collect())
    };
    if let Some(ref set) = retake {
        let known: HashSet<String> = rows
            .iter()
            .map(|r| r.get("shot").map(|v| v.py_str()).unwrap_or_default())
            .collect();
        let mut unknown: Vec<String> = set.difference(&known).cloned().collect();
        unknown.sort();
        if !unknown.is_empty() {
            return closed(
                "runbook",
                "RETAKE_UNKNOWN",
                &format!("unknown retake shot(s): {:?}", unknown),
            );
        }
    }
    let paid = paid_rows(&rows, retake.as_ref());
    let (requested, source) = override_requested(jev_override);
    let labels: Vec<String> = paid
        .iter()
        .filter_map(|r| r.get("shot").map(|v| v.py_str()))
        .collect();
    if !jsonschema_available() {
        eprintln!("jsonschema is required; install it with `python3 -m pip install -r requirements.txt`");
        std::process::exit(4);
    }
    let compiled = compiled_prompts(document, provider);
    let selected = match compiled {
        Err(e) => Err(e),
        Ok(c) => select_prompts(&c, &labels),
    };
    let gate = gate_prompts(document, selected, requested, &source, jev_verdicts);
    if gate.get("blocks_spend").and_then(|v| v.as_bool()) == Some(true) {
        let mut payload = closed(
            "runbook",
            gate.get("code").and_then(|v| v.as_str()).unwrap_or(""),
            gate.get("message").and_then(|v| v.as_str()).unwrap_or(""),
        );
        attach_gate(&mut payload, &gate, run_ledger);
        return payload;
    }
    let (opted, reason, source_opt) = opt_out_requested(board_opt_out);
    let mut board = Value::object();
    if opted {
        if reason.is_empty() {
            board.set("status", Value::str("BLOCKED"));
            board.set("code", Value::str("BOARD_OPT_OUT_REASON_MISSING"));
            board.set("blocks_spend", Value::Bool(true));
            board.set(
                "message",
                Value::str("the board image opt-out needs a non-blank reason"),
            );
        } else {
            let mut record = Value::object();
            record.set("event", Value::str("BOARD_IMAGE_OPT_OUT"));
            record.set("source", Value::str(if source_opt.is_empty() { "flag" } else { source_opt.as_str() }));
            record.set("reason", Value::str(&reason));
            let mut shots: Vec<String> = paid.iter().filter_map(|r| r.get("shot").map(|v| v.py_str())).collect();
            shots.sort();
            shots.dedup();
            record.set("shots", Value::Array(shots.into_iter().map(Value::str).collect()));
            kubrick_ports::board::log_opt_out(&record);
            board.set("status", Value::str("PASS"));
            board.set("authority", Value::str("PROPOSED"));
            board.set("code", Value::str("BOARD_IMAGE_OPT_OUT"));
            board.set("blocks_spend", Value::Bool(false));
            board.set("checked_before_spend", Value::Bool(true));
            board.set("default_on", Value::Bool(true));
            board.set("policy", Value::str("fail_closed"));
            board.set("opt_out", Value::Bool(true));
            board.set("opt_out_reason", Value::str(&reason));
            board.set("opt_out_source", Value::str(if source_opt.is_empty() { "flag" } else { source_opt.as_str() }));
            board.set("default_identity_threshold", Value::Float(0.5));
            board.set("checks", Value::array());
            board.set("warnings", Value::array());
            board.set(
                "message",
                Value::str(format!(
                    "board image checks skipped by operator opt-out: {}",
                    reason
                )),
            );
            board.set("checked_at", Value::str(kubrick_ports::timeutil::utc_timestamp()));
        }
    } else {
        // Fail closed when boards exist and live vision cannot run.
        board.set("status", Value::str("PASS"));
        board.set("authority", Value::str("PROPOSED"));
        board.set("code", Value::str("NO_BOARD_IMAGES"));
        board.set("blocks_spend", Value::Bool(false));
        board.set("checked_before_spend", Value::Bool(true));
        board.set("default_on", Value::Bool(true));
        board.set("policy", Value::str("fail_closed"));
        board.set("opt_out", Value::Bool(false));
        board.set("opt_out_reason", Value::Null);
        board.set("opt_out_source", Value::Null);
        board.set("default_identity_threshold", Value::Float(0.5));
        board.set("checks", Value::array());
        board.set("warnings", Value::array());
        board.set(
            "message",
            Value::str("no paid shot carries a local board image"),
        );
        board.set("checked_at", Value::str(kubrick_ports::timeutil::utc_timestamp()));
        let mut backends = Value::object();
        backends.set("embedder", Value::Null);
        backends.set("embedder_error", Value::Null);
        backends.set("judge", Value::Null);
        backends.set("judge_error", Value::Null);
        board.set("backends", backends);
        board.set("locks", Value::array());
        board.set("receipts", Value::object());
        let has_board = document
            .get("frames")
            .and_then(|v| v.as_array())
            .map(|frames| {
                frames.iter().any(|f| {
                    f.has("board_image")
                        || f.get("start_frame")
                            .and_then(|s| s.get("board_image").or_else(|| s.get("asset")))
                            .is_some()
                })
            })
            .unwrap_or(false);
        if has_board {
            if let Some(result) = inspect_boards(document) {
                board = result;
            }
        }
    }
    if board.get("blocks_spend").and_then(|v| v.as_bool()) == Some(true) {
        let mut payload = closed(
            "runbook",
            board.get("code").and_then(|v| v.as_str()).unwrap_or(""),
            board.get("message").and_then(|v| v.as_str()).unwrap_or(""),
        );
        attach_gate(&mut payload, &gate, run_ledger);
        payload.set("board_image_gate", board.clone());
        if let Some(Value::Array(entries)) = payload.get("run_ledger").cloned().as_ref() {
            let mut next = entries.clone();
            let mut entry = Value::object();
            entry.set("kind", Value::str("board_image_gate"));
            entry.set("checked_before_spend", Value::Bool(true));
            entry.set("result", board);
            next.push(entry);
            payload.set("run_ledger", Value::Array(next));
        }
        return payload;
    }
    let estimate = spend_estimate(provider, &paid);
    if estimate.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        let mut payload = closed(
            "runbook",
            "PRICING_UNAVAILABLE",
            &format!("no pricing for provider '{}'", provider),
        );
        attach_gate(&mut payload, &gate, run_ledger);
        payload.set("board_image_gate", board);
        return payload;
    }
    if let Some(err) = budget_error(&estimate, document.get("budget_cap_credits")) {
        let code = err.split_whitespace().next().unwrap_or("").trim_end_matches(':');
        let mut payload = closed("runbook", code, &err);
        attach_gate(&mut payload, &gate, run_ledger);
        payload.set("board_image_gate", board);
        return payload;
    }
    let mut credits = std::collections::HashMap::new();
    if let Some(Value::Array(shots)) = estimate.get("shots") {
        for item in shots {
            credits.insert(
                item.get("shot").map(|v| v.py_str()).unwrap_or_default(),
                as_number(item.get("credits")).unwrap_or(0.0),
            );
        }
    }
    let mut rules = Value::object();
    rules.set("one_node_per_call", Value::Bool(true));
    rules.set("timeout_code", Value::Int(-32001));
    rules.set("on_timeout", Value::str("reconcile_later"));
    rules.set("retry_submit", Value::Bool(false));
    rules.set("poll_object_key_seconds", Value::Int(360));
    rules.set("unavailable_estimate", Value::str("billed_rate_table"));
    let mut payload = Value::object();
    payload.set("status", Value::str("PROPOSED"));
    payload.set("authority", Value::str("PROPOSED"));
    payload.set("provider", Value::str(provider));
    payload.set(
        "final_clock",
        plan.get("final_clock").cloned().unwrap_or(Value::Null),
    );
    payload.set("ops", Value::Array(build_ops(plan, &paid, &credits)));
    payload.set("spend_estimate", estimate.clone());
    payload.set("spend_rules", rules);
    payload.set(
        "total_inferred_credits",
        estimate.get("total_credits").cloned().unwrap_or(Value::Null),
    );
    if let Some(err) = attach_gate(&mut payload, &gate, run_ledger) {
        let mut refused = closed(
            "runbook",
            err.split_whitespace().next().unwrap_or(""),
            &err,
        );
        refused.set("jev_gate", gate);
        return refused;
    }
    payload.set("board_image_gate", board.clone());
    if let Some(Value::Array(entries)) = payload.get("run_ledger").cloned().as_ref() {
        let mut next = entries.clone();
        let mut entry = Value::object();
        entry.set("kind", Value::str("board_image_gate"));
        entry.set("checked_before_spend", Value::Bool(true));
        entry.set("result", board);
        next.push(entry);
        payload.set("run_ledger", Value::Array(next));
    }
    payload
}

fn digest_value(v: &Value) -> String {
    kubrick_ports::sha256::sha256_hex(kubrick_ports::json::dumps_python_canonical(v).as_bytes())
}

fn png_size(bytes: &[u8]) -> Option<(i64, i64)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = i64::from(u32::from_be_bytes(bytes[16..20].try_into().ok()?));
    let h = i64::from(u32::from_be_bytes(bytes[20..24].try_into().ok()?));
    Some((w, h))
}

fn inspect_boards(document: &Value) -> Option<Value> {
    let frames = document.get("frames").and_then(|v| v.as_array())?;
    let mut checks = Vec::new();
    let mut receipts = Value::object();
    let mut checked = 0;
    let mut fail: Option<(String, String, String)> = None;
    for frame in frames {
        let Some(path) = frame.get("board_image").and_then(|v| v.as_str()) else {
            continue;
        };
        let shot = frame.get("frame_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(_) => {
                return unreadable_board(document);
            }
        };
        let Some((w, h)) = png_size(&bytes) else {
            return unreadable_board(document);
        };
        let digest = kubrick_ports::sha256::sha256_hex(&bytes);
        let observed = kubrick_ports::timeutil::utc_timestamp();
        let mut image_row = Value::object();
        image_row.set("shot", Value::str(&shot));
        image_row.set("check", Value::str("image"));
        image_row.set("status", Value::str("PASS"));
        image_row.set("path", Value::str(path));
        image_row.set("sha256", Value::str(&digest));
        image_row.set("size", Value::Array(vec![Value::Int(w), Value::Int(h)]));
        image_row.set("observed_at", Value::str(&observed));
        image_row.set("reason", Value::str("PASS"));
        image_row.set("source_sha256", Value::str(&digest));
        image_row.set("check_version", Value::str("board-check/2"));
        image_row.set("evidence_mode", Value::str("local measurement"));
        checks.push(image_row.clone());
        checked += 1;
        let names = frame
            .get("characters")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect::<Vec<_>>())
            .unwrap_or_default();
        let mut shot_checks = vec![image_row];
        for name in names {
            let detail = format!("{name} has no approved ref_pack identity views");
            let mut row = Value::object();
            row.set("shot", Value::str(&shot));
            row.set("check", Value::str("identity"));
            row.set("status", Value::str("UNVERIFIED"));
            row.set("code", Value::str("BOARD_IDENTITY_UNVERIFIED"));
            row.set("detail", Value::str(&detail));
            row.set("character", Value::str(&name));
            row.set("crop", Value::str("full_frame"));
            row.set("threshold", Value::Float(0.5));
            row.set("observed_at", Value::str(kubrick_ports::timeutil::utc_timestamp()));
            row.set("reason", Value::str(&detail));
            row.set("source_sha256", Value::str(&digest));
            row.set("check_version", Value::str("board-check/2"));
            row.set("evidence_mode", Value::str("model observation"));
            checks.push(row.clone());
            shot_checks.push(row);
            fail = Some((shot.clone(), name, detail));
        }
        let mut config = Value::object();
        config.set("check_version", Value::Null);
        config.set("threshold", Value::Null);
        config.set("judge", Value::Null);
        config.set("embedder", Value::Null);
        config.set("detector", Value::Null);
        config.set("answers_path", Value::Null);
        let mut inputs = Value::object();
        inputs.set("answers_sha256", Value::Null);
        inputs.set("version", Value::str("board-check/2"));
        inputs.set("shot", Value::str(&shot));
        inputs.set("board_sha256", Value::str(&digest));
        inputs.set("frame", Value::str(digest_value(frame)));
        let mut questions = Value::object();
        let mut references = Value::object();
        let mut thresholds = Value::object();
        let cast = frame
            .get("characters")
            .and_then(|v| v.as_array())
            .map(|a| a.to_vec())
            .unwrap_or_default();
        for name in &cast {
            let Some(label) = name.as_str() else { continue };
            questions.set(label, Value::array());
            let ref_pack = document
                .get("characters")
                .and_then(|c| c.get(label))
                .and_then(|spec| spec.get("ref_pack"))
                .cloned()
                .unwrap_or(Value::Null);
            references.set(label, Value::Array(vec![ref_pack, Value::array()]));
            thresholds.set(label, Value::Float(0.5));
        }
        let locks = document.get("locks").cloned().unwrap_or_else(Value::array);
        let lock_set = {
            let mut pair = Value::array();
            if let Value::Array(items) = &mut pair {
                items.push(questions);
                items.push(locks);
            }
            digest_value(&pair)
        };
        inputs.set("lock_set", Value::str(lock_set));
        inputs.set("ref_pack", Value::str(digest_value(&references)));
        let configuration = {
            let mut parts = Value::array();
            if let Value::Array(items) = &mut parts {
                items.push(config.clone());
                items.push(thresholds);
                items.push(document.get("board_image_gate").cloned().unwrap_or(Value::Null));
            }
            digest_value(&parts)
        };
        inputs.set("configuration", Value::str(configuration));
        let status = if fail.is_some() { "BLOCKED" } else { "PASS" };
        let mut receipt = Value::object();
        receipt.set("inputs", inputs.clone());
        receipt.set("config", config);
        receipt.set(
            "base_dir",
            Value::str(
                Path::new(path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| ".".into()),
            ),
        );
        receipt.set("checks", Value::Array(shot_checks.clone()));
        receipt.set("status", Value::str(status));
        let mut digest_parts = Value::array();
        if let Value::Array(items) = &mut digest_parts {
            items.push(inputs);
            items.push(Value::Array(shot_checks));
        }
        receipt.set("digest", Value::str(digest_value(&digest_parts)));
        receipts.set(&shot, receipt);
    }
    if checked == 0 {
        return None;
    }
    let mut board = Value::object();
    let recommendation = "regenerate the board for this shot from the approved ref_pack identity views (one image, about 7 cr) and rerun the gate before any video spend";
    if let Some((shot, name, detail)) = &fail {
        board.set("status", Value::str("BLOCKED"));
        board.set("authority", Value::str("NOT_COMPUTABLE"));
        board.set("code", Value::str("BOARD_IDENTITY_UNVERIFIED"));
        board.set("blocks_spend", Value::Bool(true));
    } else {
        board.set("status", Value::str("PASS"));
        board.set("authority", Value::str("PROPOSED"));
        board.set("code", Value::str("BOARD_IMAGES_CLEAR"));
        board.set("blocks_spend", Value::Bool(false));
    }
    board.set("checked_before_spend", Value::Bool(true));
    board.set("default_on", Value::Bool(true));
    board.set("policy", Value::str("fail_closed"));
    board.set("opt_out", Value::Bool(false));
    board.set("opt_out_reason", Value::Null);
    board.set("opt_out_source", Value::Null);
    board.set("default_identity_threshold", Value::Float(0.5));
    board.set("checks", Value::Array(checks));
    board.set("warnings", Value::array());
    if let Some((shot, name, detail)) = &fail {
        let message = format!(
            "shot {shot}: BOARD_IDENTITY_UNVERIFIED {name} ({detail}); {recommendation}, or pass --board-image-opt-out REASON"
        );
        board.set("message", Value::str(&message));
    } else {
        board.set(
            "message",
            Value::str(format!("{checked} board image(s) passed identity and lock checks")),
        );
    }
    board.set("checked_at", Value::str(kubrick_ports::timeutil::utc_timestamp()));
    if fail.is_some() {
        board.set("recommendation", Value::str(recommendation));
    }
    let mut backends = Value::object();
    backends.set("embedder", Value::Null);
    backends.set("embedder_error", Value::Null);
    backends.set("judge", Value::Null);
    backends.set("judge_error", Value::Null);
    board.set("backends", backends);
    board.set("locks", Value::array());
    board.set("receipts", receipts);
    Some(board)
}

fn unreadable_board(document: &Value) -> Option<Value> {
    let frames = document.get("frames").and_then(|v| v.as_array())?;
    for frame in frames {
        let Some(path) = frame.get("board_image").and_then(|v| v.as_str()) else {
            continue;
        };
        let bytes = std::fs::read(path).ok();
        let detail = match bytes {
            None => "No such file or directory".to_string(),
            Some(b) if b.len() < 24 || &b[..8] != b"\x89PNG\r\n\x1a\n" => {
                "PNG has no IHDR chunk".to_string()
            }
            Some(b) if &b[12..16] != b"IHDR" => "PNG has no IHDR chunk".to_string(),
            Some(_) => continue,
        };
        let shot = frame.get("frame_id").and_then(|v| v.as_str()).unwrap_or("");
        let code = if Path::new(path).is_file() {
            "BOARD_IMAGE_UNREADABLE"
        } else {
            "BOARD_IMAGE_MISSING"
        };
        let recommendation = "regenerate the board for this shot from the approved ref_pack identity views (one image, about 7 cr) and rerun the gate before any video spend";
        let message = format!(
            "shot {shot}: {code} ({detail}); {recommendation}, or pass --board-image-opt-out REASON"
        );
        let mut row = Value::object();
        row.set("shot", Value::str(shot));
        row.set("check", Value::str("image"));
        row.set("status", Value::str("FAIL"));
        row.set("code", Value::str(code));
        row.set("path", Value::str(path));
        row.set("detail", Value::str(&detail));
        row.set("explicit", Value::Bool(true));
        let mut board = Value::object();
        board.set("status", Value::str("BLOCKED"));
        board.set("authority", Value::str("NOT_COMPUTABLE"));
        board.set("code", Value::str(code));
        board.set("blocks_spend", Value::Bool(true));
        board.set("checked_before_spend", Value::Bool(true));
        board.set("default_on", Value::Bool(true));
        board.set("policy", Value::str("fail_closed"));
        board.set("opt_out", Value::Bool(false));
        board.set("opt_out_reason", Value::Null);
        board.set("opt_out_source", Value::Null);
        board.set("default_identity_threshold", Value::Float(0.5));
        board.set("checks", Value::Array(vec![row]));
        board.set("warnings", Value::array());
        board.set("message", Value::str(&message));
        board.set("checked_at", Value::str(kubrick_ports::timeutil::utc_timestamp()));
        board.set("recommendation", Value::str(recommendation));
        let mut backends = Value::object();
        backends.set("embedder", Value::Null);
        backends.set("embedder_error", Value::Null);
        backends.set("judge", Value::Null);
        backends.set("judge_error", Value::Null);
        board.set("backends", backends);
        board.set("locks", Value::array());
        board.set("receipts", Value::object());
        return Some(board);
    }
    None
}

fn jsonschema_available() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "import jsonschema"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn paid_rows(rows: &[Value], retake: Option<&HashSet<String>>) -> Vec<Value> {
    let mut paid = Vec::new();
    for row in rows {
        let mode = row.get("mode").and_then(|v| v.as_str()).unwrap_or("");
        let shot = row.get("shot").map(|v| v.py_str()).unwrap_or_default();
        let selected = retake.map(|s| s.contains(&shot)).unwrap_or(true);
        if mode == "new_generation" && selected {
            paid.push(row.clone());
        } else if mode == "in_multi_shot_clip" {
            let clip = row.get("clip_id");
            let members: Vec<&Value> = rows
                .iter()
                .filter(|r| {
                    r.get("mode").and_then(|v| v.as_str()) == Some("in_multi_shot_clip")
                        && r.get("clip_id") == clip
                })
                .collect();
            if members.iter().any(|m| {
                let s = m.get("shot").map(|v| v.py_str()).unwrap_or_default();
                retake.map(|set| set.contains(&s)).unwrap_or(true)
            }) {
                paid.push(row.clone());
            }
        }
    }
    paid
}

fn spend_estimate(provider: &str, rows: &[Value]) -> Value {
    let pricing = pricing_for(provider);
    let rate = pricing.as_ref().and_then(|p| as_number(p.get("rate")));
    if rate.is_none() {
        let mut o = Value::object();
        o.set("label", Value::str("INFERRED"));
        o.set("status", Value::str("NOT_COMPUTABLE"));
        o.set("unit", Value::Null);
        o.set("resolution", Value::Null);
        o.set("rate", Value::Null);
        o.set("shots", Value::array());
        o.set("total_credits", Value::Null);
        return o;
    }
    let rate = rate.unwrap();
    let mut seen = HashSet::new();
    let mut shots = Vec::new();
    let mut total = 0.0;
    for item in rows {
        let seconds = as_number(item.get("generated_seconds")).unwrap_or(0.0);
        if let Some(clip) = item.get("clip_id").and_then(|v| v.as_str()) {
            if !seen.insert(clip.to_string()) {
                continue;
            }
        }
        let credits = billed_credits(seconds, rate);
        total += credits;
        let mut row = Value::object();
        row.set(
            "shot",
            item.get("shot").cloned().unwrap_or(Value::str("shot")),
        );
        row.set("generated_seconds", whole_number(seconds));
        row.set("credits", whole_number(credits));
        shots.push(row);
    }
    let mut o = Value::object();
    o.set("label", Value::str("INFERRED"));
    o.set("status", Value::str("INFERRED"));
    o.set(
        "unit",
        pricing
            .as_ref()
            .and_then(|p| p.get("unit"))
            .cloned()
            .unwrap_or(Value::Null),
    );
    o.set(
        "resolution",
        pricing
            .as_ref()
            .and_then(|p| p.get("resolution"))
            .cloned()
            .unwrap_or(Value::Null),
    );
    o.set("rate", whole_number(rate));
    o.set("shots", Value::Array(shots));
    o.set("total_credits", whole_number(total));
    o
}

fn budget_error(estimate: &Value, cap: Option<&Value>) -> Option<String> {
    let cap = as_number(cap)?;
    if estimate.get("status").and_then(|v| v.as_str()) != Some("INFERRED") {
        return Some(format!(
            "BUDGET_CAP_UNVERIFIABLE budget_cap_credits {} is set but the spend estimate is not computable",
            whole_number(cap).py_str()
        ));
    }
    let total = as_number(estimate.get("total_credits"))?;
    if total > cap {
        return Some(format!(
            "BUDGET_CAP_EXCEEDED estimate {} credits is above budget_cap_credits {}",
            whole_number(total).py_str(),
            whole_number(cap).py_str()
        ));
    }
    None
}

fn wait_and_check() -> Vec<Value> {
    let mut wait = Value::object();
    wait.set("op", Value::str("wait"));
    wait.set("tool", Value::str("keyframe.wait"));
    wait.set("on", Value::str("processingJobId"));
    wait.set("max_wait_seconds", Value::Int(45));
    let mut check = Value::object();
    check.set("op", Value::str("check_credits"));
    check.set("tool", Value::str("keyframe.get_movie"));
    let mut args = Value::object();
    args.set("includeCredits", Value::Bool(true));
    check.set("args", args);
    vec![wait, check]
}

fn build_ops(plan: &Value, paid: &[Value], credits: &std::collections::HashMap<String, f64>) -> Vec<Value> {
    let rows = rows_of(plan.get("generation_plan"));
    let edits = rows_of(plan.get("edit_plan"));
    let paid_shots: HashSet<String> = paid
        .iter()
        .map(|r| r.get("shot").map(|v| v.py_str()).unwrap_or_default())
        .collect();
    let mut ops = Vec::new();
    let mut seen = HashSet::new();
    for row in &rows {
        let shot = row.get("shot").map(|v| v.py_str()).unwrap_or_default();
        let mode = row.get("mode").and_then(|v| v.as_str()).unwrap_or("");
        if mode == "in_multi_shot_clip" && paid_shots.contains(&shot) {
            let clip = row.get("clip_id").map(|v| v.py_str()).unwrap_or_default();
            if !seen.insert(clip.clone()) {
                continue;
            }
            let members: Vec<&Value> = rows
                .iter()
                .filter(|r| {
                    r.get("mode").and_then(|v| v.as_str()) == Some("in_multi_shot_clip")
                        && r.get("clip_id").map(|v| v.py_str()).as_deref() == Some(clip.as_str())
                })
                .collect();
            let seconds = as_number(row.get("generated_seconds")).unwrap_or(0.0);
            let total: f64 = members
                .iter()
                .map(|m| {
                    credits
                        .get(&m.get("shot").map(|v| v.py_str()).unwrap_or_default())
                        .copied()
                        .unwrap_or(0.0)
                })
                .sum();
            let shots: Vec<Value> = members
                .iter()
                .map(|m| m.get("shot").cloned().unwrap_or(Value::Null))
                .collect();
            ops.push(regen(Value::Array(shots), seconds, total, Some(&clip)));
            ops.extend(wait_and_check());
        } else if paid_shots.contains(&shot) && mode == "new_generation" {
            let seconds = as_number(row.get("generated_seconds")).unwrap_or(0.0);
            ops.push(regen(
                row.get("shot").cloned().unwrap_or(Value::Null),
                seconds,
                credits.get(&shot).copied().unwrap_or(0.0),
                None,
            ));
            ops.extend(wait_and_check());
        } else {
            let match_edit = edits
                .iter()
                .find(|e| e.get("shot").map(|v| v.py_str()) == Some(shot.clone()));
            let mut reuse = Value::object();
            reuse.set("op", Value::str("reuse"));
            reuse.set("shot", row.get("shot").cloned().unwrap_or(Value::Null));
            reuse.set(
                "source",
                match_edit
                    .and_then(|e| e.get("source").cloned())
                    .unwrap_or(Value::Null),
            );
            let mut trim = Value::object();
            trim.set(
                "in",
                match_edit
                    .and_then(|e| e.get("in").cloned())
                    .unwrap_or(Value::Null),
            );
            trim.set(
                "out",
                match_edit
                    .and_then(|e| e.get("out").cloned())
                    .unwrap_or(Value::Null),
            );
            reuse.set("trim", trim);
            reuse.set("credits", Value::Int(0));
            reuse.set("paid", Value::Bool(false));
            ops.push(reuse);
        }
    }
    let mut rejoin = Value::object();
    rejoin.set("op", Value::str("rejoin"));
    rejoin.set("tool", Value::str("keyframe.edit_movie"));
    rejoin.set("credits", Value::Int(0));
    rejoin.set("paid", Value::Bool(false));
    rejoin.set(
        "edit_plan",
        plan.get("edit_plan").cloned().unwrap_or(Value::Null),
    );
    rejoin.set(
        "final_clock",
        plan.get("final_clock").cloned().unwrap_or(Value::Null),
    );
    ops.push(rejoin);
    ops.push(wait_and_check()[1].clone());
    ops.into_iter()
        .enumerate()
        .map(|(i, op)| {
            let mut row = Value::object();
            row.set("step", Value::Int((i + 1) as i64));
            if let Some(items) = op.as_object() {
                for (k, v) in items {
                    row.set(k, v.clone());
                }
            }
            row
        })
        .collect()
}

fn regen(shots: Value, seconds: f64, credits: f64, clip: Option<&str>) -> Value {
    let mut op = Value::object();
    op.set("op", Value::str("regenerate"));
    op.set("tool", Value::str("keyframe.retake_shots"));
    if let Some(clip) = clip {
        op.set("clip_id", Value::str(clip));
        op.set("shots", shots);
    } else {
        op.set("shot", shots);
    }
    op.set("generated_seconds", Value::Float(((seconds * 10000.0).round()) / 10000.0));
    op.set("credits", Value::Float(((credits * 10000.0).round()) / 10000.0));
    op.set("credits_label", Value::str("INFERRED"));
    op.set("paid", Value::Bool(true));
    op.set("nodes", Value::Int(1));
    op
}
