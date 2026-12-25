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
        board.set("code", Value::str("NO_BOARD_IMAGES"));
        board.set("blocks_spend", Value::Bool(false));
        board.set(
            "message",
            Value::str("no paid shot carries a local board image"),
        );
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
            board.set("status", Value::str("BLOCKED"));
            board.set("code", Value::str("BOARD_IDENTITY_UNVERIFIED"));
            board.set("blocks_spend", Value::Bool(true));
            board.set(
                "message",
                Value::str("board image checks could not run; fail closed"),
            );
        }
    }
    if board.get("blocks_spend").and_then(|v| v.as_bool()) == Some(true) {
        let mut payload = closed(
            "runbook",
            board.get("code").and_then(|v| v.as_str()).unwrap_or(""),
            board.get("message").and_then(|v| v.as_str()).unwrap_or(""),
        );
        attach_gate(&mut payload, &gate, run_ledger);
        payload.set("board_image_gate", board);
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
    payload.set("board_image_gate", board);
    payload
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
