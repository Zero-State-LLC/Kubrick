use kubrick_ports::cli::Args;
use kubrick_ports::jev::{attach_gate, gate_prompts, override_requested, prompts_for_cues};
use kubrick_ports::value::{as_number, Value};
use kubrick_ports::video_prep::{closed, emit, frame_label_matches, frames_of, prepare, timeline, Prepared};

fn main() {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        print!(
            "usage: video_cues.py [-h] --input INPUT [--provider PROVIDER] [--takes TAKES]\n                     [--take SHOT=TAKE_ID] [--output OUTPUT]\n                     [--accept-clock-delta] [--jev-override]\n                     [--jev-verdicts JEV_VERDICTS] [--run-ledger RUN_LEDGER]\n\nPROPOSED dialogue cue sheet and mix plan (prep only)\n\noptions:\n  -h, --help            show this help message and exit\n  --input INPUT         storyboard plan (YAML/JSON)\n  --provider PROVIDER\n  --takes TAKES\n  --take SHOT=TAKE_ID\n  --output OUTPUT\n  --accept-clock-delta\n  --jev-override        allow spend when Jev is unreachable; the override is\n                        logged\n  --jev-verdicts JEV_VERDICTS\n                        JSON file of recorded verdicts keyed by the judged\n                        prompt and holds\n  --run-ledger RUN_LEDGER\n                        append the gate result to this run ledger\n"
        );
        return;
    }
    let args = Args::parse(
        &["--accept-clock-delta", "--jev-override", "--help", "-h"],
        &["--take"],
    );
    let Some(input) = args.get("--input") else {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    };
    match prepare(
        input,
        args.get_or("--provider", "keyframe"),
        args.get("--takes"),
        &args.all("--take"),
        args.flag("--accept-clock-delta"),
        None,
    ) {
        Prepared::Closed(p) => std::process::exit(emit(args.get("--output"), "cues", p)),
        Prepared::Ready(document, plan) => {
            let payload = cue_sheet(
                &document,
                &plan,
                args.flag("--jev-override"),
                args.get("--jev-verdicts"),
                args.get("--run-ledger"),
            );
            std::process::exit(emit(args.get("--output"), "cues", payload));
        }
    }
}

fn parse_line(raw: &Value) -> Option<(Option<String>, String)> {
    if let Some(s) = raw.as_str() {
        if let Some((speaker, text)) = s.split_once(':') {
            let speaker = speaker.trim();
            return Some((
                if speaker.is_empty() {
                    None
                } else {
                    Some(speaker.to_string())
                },
                text.trim().to_string(),
            ));
        }
        return Some((None, s.trim().to_string()));
    }
    if raw.is_object() {
        let speaker = raw.get("character").or_else(|| raw.get("speaker"));
        let text = raw.get("line").or_else(|| raw.get("text"));
        if let Some(t) = text.and_then(|v| v.as_str()) {
            return Some((speaker.map(|v| v.py_str()), t.trim().to_string()));
        }
    }
    None
}

fn voice_of(document: &Value, speaker: &str) -> Option<Value> {
    let Value::Object(chars) = document.get("characters")? else {
        return None;
    };
    for (name, entry) in chars {
        if name.eq_ignore_ascii_case(speaker) && entry.is_object() {
            return entry.get("voice").filter(|v| v.is_object()).cloned();
        }
    }
    None
}

fn resolve_voice(document: &Value, speaker: Option<&str>, shot: Option<&Value>) -> (Option<String>, Option<String>) {
    let voice = speaker.and_then(|s| voice_of(document, s));
    let Some(voice) = voice else {
        return (None, None);
    };
    if voice.get("speaks").and_then(|v| v.as_bool()) == Some(false) {
        return (
            None,
            Some(format!(
                "speaker '{}' is locked silent but speaks in shot {}",
                speaker.unwrap_or(""),
                shot.map(|v| format!("'{}'", v.py_str())).unwrap_or_else(|| "None".into())
            )),
        );
    }
    let banned: Vec<String> = voice
        .get("never_clone_of")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().map(|x| x.py_str().to_ascii_lowercase()).collect())
        .unwrap_or_default();
    for key in ["library_id", "voice_id", "name"] {
        if let Some(ident) = voice.get(key).and_then(|v| v.as_str()) {
            if !ident.is_empty() && banned.iter().any(|b| b == &ident.to_ascii_lowercase()) {
                return (
                    None,
                    Some(format!(
                        "voice '{}' for '{}' in shot {} is in never_clone_of",
                        ident,
                        speaker.unwrap_or(""),
                        shot.map(|v| format!("'{}'", v.py_str())).unwrap_or_else(|| "None".into())
                    )),
                );
            }
        }
    }
    let vid = voice
        .get("library_id")
        .or_else(|| voice.get("voice_id"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    (vid, None)
}

fn build_cues(document: &Value, rows: &[Value]) -> Result<(Vec<Value>, Vec<Value>), String> {
    let mut cues = Vec::new();
    let mut warnings = Vec::new();
    let frames = frames_of(document);
    for row in rows {
        let frame = frames
            .iter()
            .find(|f| frame_label_matches(f, row.get("shot")));
        let lines = frame.and_then(|f| f.get("speech_lines"));
        let list = match lines {
            Some(Value::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        for raw in list {
            let Some((speaker, text)) = parse_line(&raw) else {
                continue;
            };
            let (voice, violation) = resolve_voice(document, speaker.as_deref(), row.get("shot"));
            if let Some(v) = violation {
                return Err(v);
            }
            if voice.is_none() {
                let mut w = Value::object();
                w.set("code", Value::str("VOICE_UNASSIGNED"));
                w.set("shot", row.get("shot").cloned().unwrap_or(Value::Null));
                w.set(
                    "speaker",
                    speaker.clone().map(Value::str).unwrap_or(Value::Null),
                );
                w.set("message", Value::str("no library_id/voice_id for speaker"));
                warnings.push(w);
            }
            let mut cue = Value::object();
            cue.set("cue", Value::Int((cues.len() + 1) as i64));
            cue.set("shot", row.get("shot").cloned().unwrap_or(Value::Null));
            cue.set("start", row.get("start").cloned().unwrap_or(Value::Null));
            cue.set("end", row.get("end").cloned().unwrap_or(Value::Null));
            cue.set(
                "speaker",
                speaker.map(Value::str).unwrap_or(Value::Null),
            );
            cue.set("text", Value::str(&text));
            cue.set("characters", Value::Int(text.chars().count() as i64));
            cue.set("voice", voice.map(Value::str).unwrap_or(Value::Null));
            cues.push(cue);
        }
    }
    Ok((cues, warnings))
}

fn estimate(document: &Value, cues: &[Value]) -> Result<Value, String> {
    let cfg = document
        .get("elevenlabs")
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(Value::object);
    let raw_rate = cfg.get("credits_per_character").cloned().unwrap_or(Value::Float(1.0));
    let Some(rate) = as_number(Some(&raw_rate)).or_else(|| raw_rate.as_f64()) else {
        return Err("ELEVENLABS_RATE_INVALID".into());
    };
    if rate < 0.0 {
        return Err("ELEVENLABS_RATE_INVALID".into());
    }
    let cap = if cfg.has("cap_credits") {
        as_number(cfg.get("cap_credits"))
    } else {
        None
    };
    if cfg.has("cap_credits") && cap.is_none() {
        return Err("ELEVENLABS_CAP_UNVERIFIABLE".into());
    }
    let chars: i64 = cues
        .iter()
        .map(|c| c.get("characters").and_then(|v| v.as_i64()).unwrap_or(0))
        .sum();
    let total = ((rate * chars as f64) * 10000.0).round() / 10000.0;
    let mut est = Value::object();
    est.set("label", Value::str("INFERRED"));
    est.set("credits_per_character", if rate.fract()==0.0 { Value::Float(rate) } else { Value::Float(rate) });
    est.set("characters", Value::Int(chars));
    est.set("total_credits", Value::Float(total));
    est.set("cap_credits", cap.map(Value::Float).unwrap_or(Value::Null));
    est.set(
        "within_cap",
        cap.map(|c| Value::Bool(total <= c)).unwrap_or(Value::Null),
    );
    Ok(est)
}

fn amount(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Bool(_)) | None => None,
        Some(Value::Int(n)) if *n >= 0 => Some(*n as f64),
        Some(Value::Float(n)) if *n >= 0.0 => Some(*n),
        _ => None,
    }
}

fn shown(value: f64) -> Value {
    if value.fract() == 0.0 {
        Value::Int(value as i64)
    } else {
        Value::Float(value)
    }
}

fn sfx_line(status: &str, credits: Value, line: &str) -> Value {
    let mut o = Value::object();
    o.set("status", Value::str(status));
    o.set("credits", credits);
    o.set("line", Value::str(line));
    o.set("source", Value::str("fixture"));
    o
}

fn sfx_estimate(document: &Value, frames: &[Value]) -> Value {
    let mut effects = Vec::new();
    for frame in frames {
        let Some(raw) = frame.get("sfx") else { continue };
        let shot = frame
            .get("shot_id")
            .or_else(|| frame.get("frame_id"))
            .cloned()
            .unwrap_or(Value::Null);
        let entries = match raw {
            Value::Array(a) => a.clone(),
            other => vec![other.clone()],
        };
        for entry in entries {
            effects.push((shot.clone(), entry));
        }
    }
    let bad = sfx_line("NOT_COMPUTABLE", Value::Null, "sfx not computable");
    let raw = document.get("sfx");
    if raw.is_some() && !raw.unwrap().is_object() {
        return bad;
    }
    let cfg = raw.cloned().unwrap_or_else(Value::object);
    if cfg.has("credits") {
        let Some(flat) = amount(cfg.get("credits")) else {
            return bad;
        };
        let shown_v = shown(flat);
        let mut line = sfx_line(
            "PROPOSED",
            shown_v.clone(),
            &format!("sfx {}", shown_v.py_str()),
        );
        line.set("effects", Value::Int(effects.len() as i64));
        return line;
    }
    if effects.is_empty() {
        let mut line = sfx_line("PROPOSED", Value::Int(0), "sfx 0");
        line.set("effects", Value::Int(0));
        return line;
    }
    if !cfg.has("credits_per_second") {
        let mut line = sfx_line("MISSING", Value::Null, "sfx estimate missing");
        line.set("code", Value::str("SFX_ESTIMATE_MISSING"));
        line.set("effects", Value::Int(effects.len() as i64));
        return line;
    }
    let Some(rate) = amount(cfg.get("credits_per_second")) else {
        return bad;
    };
    let default = if cfg.has("default_seconds") {
        amount(cfg.get("default_seconds"))
    } else {
        None
    };
    if cfg.has("default_seconds") && default.is_none() {
        return bad;
    }
    let mut detail = Vec::new();
    let mut total = 0.0;
    for (shot, entry) in effects {
        let mut name = entry.clone();
        let mut seconds = default;
        if entry.is_object() {
            name = entry
                .get("effect")
                .or_else(|| entry.get("name"))
                .cloned()
                .unwrap_or(Value::Null);
            if entry.has("seconds") {
                seconds = amount(entry.get("seconds"));
            }
        }
        let Some(name_s) = name.as_str() else {
            return bad;
        };
        if name_s.trim().is_empty() || seconds.is_none() {
            return bad;
        }
        let seconds = seconds.unwrap();
        let cost = ((seconds * rate) * 10000.0).round() / 10000.0;
        total += cost;
        let mut row = Value::object();
        row.set("shot", shot);
        row.set("effect", Value::str(name_s.trim()));
        row.set("seconds", shown(seconds));
        row.set("credits", shown(cost));
        detail.push(row);
    }
    let shown_total = shown(((total * 10000.0).round()) / 10000.0);
    let mut line = sfx_line(
        "PROPOSED",
        shown_total.clone(),
        &format!("sfx {}", shown_total.py_str()),
    );
    line.set("effects", Value::Int(detail.len() as i64));
    line.set("credits_per_second", shown(rate));
    line.set("effects_detail", Value::Array(detail));
    line
}

fn cue_sheet(
    document: &Value,
    plan: &Value,
    jev_override: bool,
    jev_verdicts: Option<&str>,
    run_ledger: Option<&str>,
) -> Value {
    let rows = match timeline(plan) {
        Ok(r) => r,
        Err(e) => return closed("cues", "EDIT_PLAN_INVALID", &e),
    };
    let (cues, warnings) = match build_cues(document, &rows) {
        Ok(v) => v,
        Err(e) => return closed("cues", "VOICE_LOCK_VIOLATION", &e),
    };
    let (requested, source) = override_requested(jev_override);
    let gate = gate_prompts(
        document,
        prompts_for_cues(document, &cues),
        requested,
        &source,
        jev_verdicts,
    );
    if gate.get("blocks_spend").and_then(|v| v.as_bool()) == Some(true) {
        let mut payload = closed(
            "cues",
            gate.get("code").and_then(|v| v.as_str()).unwrap_or(""),
            gate.get("message").and_then(|v| v.as_str()).unwrap_or(""),
        );
        attach_gate(&mut payload, &gate, run_ledger);
        return payload;
    }
    let est = match estimate(document, &cues) {
        Ok(v) => v,
        Err(code) => {
            let mut payload = closed(
                "cues",
                &code,
                "elevenlabs pricing/cap config is not a valid number",
            );
            attach_gate(&mut payload, &gate, run_ledger);
            return payload;
        }
    };
    if est.get("within_cap").and_then(|v| v.as_bool()) == Some(false) {
        let mut payload = closed(
            "cues",
            "ELEVENLABS_CAP_EXCEEDED",
            &format!(
                "inferred {} credits exceed cap {}",
                est.get("total_credits").unwrap().py_str(),
                est.get("cap_credits").unwrap().py_str()
            ),
        );
        attach_gate(&mut payload, &gate, run_ledger);
        return payload;
    }
    let cued: Vec<Value> = frames_of(document)
        .into_iter()
        .filter(|frame| rows.iter().any(|row| frame_label_matches(frame, row.get("shot"))))
        .collect();
    let sfx = sfx_estimate(document, &cued);
    if sfx.get("status").and_then(|v| v.as_str()) == Some("MISSING") {
        let mut refused = closed(
            "cues",
            "SFX_ESTIMATE_MISSING",
            "frames declare sfx but the plan has no sfx.credits or sfx.credits_per_second",
        );
        attach_gate(&mut refused, &gate, run_ledger);
        return refused;
    }
    if sfx.get("status").and_then(|v| v.as_str()) != Some("PROPOSED") {
        let mut refused = closed("cues", "SFX_NOT_COMPUTABLE", "sfx estimate is not a fixture number");
        attach_gate(&mut refused, &gate, run_ledger);
        return refused;
    }
    let mix = {
        let mut ducked = Value::object();
        ducked.set("name", Value::str("ducked"));
        ducked.set("music_under_dialogue_db", Value::Int(-12));
        ducked.set("integrated_lufs", Value::Int(-14));
        ducked.set("true_peak_dbtp", Value::Int(-1));
        let mut muted = Value::object();
        muted.set("name", Value::str("muted"));
        muted.set("music_under_dialogue_db", Value::Null);
        muted.set("integrated_lufs", Value::Int(-14));
        muted.set("true_peak_dbtp", Value::Int(-1));
        vec![ducked, muted]
    };
    let mut payload = Value::object();
    payload.set("status", Value::str("PROPOSED"));
    payload.set("authority", Value::str("PROPOSED"));
    payload.set(
        "final_clock",
        plan.get("final_clock").cloned().unwrap_or(Value::Null),
    );
    payload.set("cues", Value::Array(cues));
    payload.set("mix_variants", Value::Array(mix));
    payload.set("elevenlabs_estimate", est);
    payload.set("sfx_estimate", sfx);
    payload.set("warnings", Value::Array(warnings));
    if let Some(err) = attach_gate(&mut payload, &gate, run_ledger) {
        let mut refused = closed("cues", err.split_whitespace().next().unwrap_or(""), &err);
        refused.set("jev_gate", gate.clone());
        let mut entry = Value::object();
        entry.set("kind", Value::str("jev_gate"));
        entry.set("checked_before_spend", Value::Bool(true));
        entry.set("result", gate);
        entry.set("ledger_error", Value::str(err));
        refused.set("run_ledger", Value::Array(vec![entry]));
        return refused;
    }
    payload
}
