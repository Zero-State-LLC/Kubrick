include!("../common.rs");
include!("../vision_core.rs");

fn as_text_qc(value: Option<&Value>) -> String {
    value.and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
}

fn ffmpeg_opted_in(document: &Value) -> bool {
    if matches!(document.get("ffmpeg"), Some(Value::Bool(true))) {
        return true;
    }
    matches!(document.get("opt_in").and_then(|v| v.get("ffmpeg")), Some(Value::Bool(true)))
}

fn qc_defect(code: &str, hold_id: &str) -> Value {
    Value::Map(vec![
        ("hold_id".into(), Value::Str(hold_id.into())),
        ("score".into(), Value::Int(2)),
        ("defect_code".into(), Value::Str(code.into())),
        ("t_start".into(), Value::Null),
        ("t_end".into(), Value::Null),
    ])
}

fn times_qc(value: Option<&Value>) -> Option<Vec<f64>> {
    let Value::List(items) = value? else { return None };
    let mut found = Vec::new();
    for item in items {
        let number = if item.as_map().is_some() {
            as_number_qc(item.get("t"))
        } else {
            as_number_qc(Some(item))
        }?;
        found.push(number);
    }
    Some(found)
}

fn vlm(document: &Value) -> (Vec<Value>, Option<String>) {
    let Some(raw) = document.get("vlm") else { return (vec![], None) };
    if raw.as_map().is_none() {
        return (vec![], Some("vlm verdict must be an object".into()));
    }
    let live = matches!(raw.get("live"), Some(Value::Bool(true)));
    let named = !as_text_qc(raw.get("provider")).is_empty() || !as_text_qc(raw.get("endpoint")).is_empty();
    if live || named {
        return (vec![], Some("VLM calls are not run; supply a fixture verdict".into()));
    }
    let status = as_text_qc(raw.get("status")).to_lowercase();
    let incomplete = status == "not_computable";
    let defects_present = raw.get("defects").map(|v| v.truthy()).unwrap_or(false);
    if status.is_empty() || (incomplete && !defects_present) {
        return (vec![], Some("vlm fixture verdict is not computable".into()));
    }
    if status == "pass" {
        if defects_present {
            return (vec![], Some("passing VLM record contains defects".into()));
        }
        return (vec![], None);
    }
    if status != "fail" && !incomplete {
        return (vec![], Some("vlm fixture status must be pass, fail, or not_computable".into()));
    }
    let Some(Value::List(rows)) = raw.get("defects") else {
        return (vec![], Some("vlm fail verdict has no defects".into()));
    };
    let mut defects = Vec::new();
    for item in rows {
        if item.as_map().is_none() || as_text_qc(item.get("defect_code")).is_empty() {
            return (vec![], Some("malformed VLM defect".into()));
        }
        let code = as_text_qc(item.get("defect_code"));
        let hold = {
            let named = as_text_qc(item.get("hold_id"));
            if named.is_empty() { "vlm".into() } else { named }
        };
        let mut defect = qc_defect(&code, &hold);
        let start = as_number_qc(item.get("t_start"));
        let end = as_number_qc(item.get("t_end"));
        let samples = times_qc(item.get("failed_samples").or(Some(&Value::List(vec![]))));
        let timed = item.get("t_start").map(|v| !matches!(v, Value::Null)).unwrap_or(false)
            || item.get("t_end").map(|v| !matches!(v, Value::Null)).unwrap_or(false)
            || item.get("failed_samples").map(|v| v.truthy()).unwrap_or(false);
        if timed {
            let duration = as_number_qc(document.get("duration_seconds"));
            let bad = start.is_none() || end.is_none()
                || !(start.unwrap() >= 0.0 && start.unwrap() <= end.unwrap())
                || duration.map(|d| end.unwrap() > d).unwrap_or(false)
                || samples.is_none()
                || samples.as_ref().unwrap().iter().any(|t| *t < start.unwrap() || *t > end.unwrap());
            if bad {
                return (vec![], Some("inconsistent VLM defect timing".into()));
            }
        }
        let mut start = start;
        let mut end = end;
        let samples = samples.unwrap_or_default();
        if start == Some(0.0) && end == Some(0.0) && samples.is_empty() {
            start = None;
            end = None;
        }
        if let Value::Map(map) = &mut defect {
            map_set(map, "t_start", opt_num(start));
            map_set(map, "t_end", opt_num(end));
            map.push(("failed_samples".into(), Value::List(samples.into_iter().map(num_json).collect())));
        }
        defects.push(defect);
    }
    if defects.is_empty() {
        return (vec![], Some("vlm fail verdict has no defects".into()));
    }
    (defects, if incomplete { Some("some VLM holds are unverified".into()) } else { None })
}

fn identity(document: &Value) -> (Vec<Value>, Option<String>) {
    let Some(raw) = document.get("identity") else { return (vec![], None) };
    if raw.as_map().is_none() {
        return (vec![], Some("identity similarity must be an object".into()));
    }
    let similarity = as_number_qc(raw.get("similarity"));
    let mut threshold = as_number_qc(raw.get("threshold"));
    if threshold.is_none() {
        threshold = if raw.get("threshold").is_none() { Some(0.85) } else { None };
    }
    let (Some(similarity), Some(threshold)) = (similarity, threshold) else {
        return (vec![], Some("identity similarity or threshold is missing".into()));
    };
    let metric = raw.get("metric").cloned().unwrap_or(Value::Str("cosine".into()));
    let floor = match metric.as_str() {
        Some("cosine") => -1.0,
        Some("normalized") => 0.0,
        _ => return (vec![], Some("unknown identity metric".into())),
    };
    if ![similarity, threshold].iter().all(|n| *n >= floor && *n <= 1.0) {
        return (vec![], Some("identity value outside metric range".into()));
    }
    if similarity < threshold {
        (vec![qc_defect("identity", "identity")], None)
    } else {
        (vec![], None)
    }
}

fn timestamps(document: &Value, samples: &[f64]) -> (Vec<Value>, Option<String>) {
    if document.get("timestamps").is_none() {
        return (vec![], None);
    }
    let duration = as_number_qc(document.get("duration_seconds"));
    let times = times_qc(document.get("timestamps"));
    let (Some(duration), Some(times)) = (duration, times) else {
        return (vec![], Some("timestamps are not a list of times inside the duration".into()));
    };
    if times.iter().any(|point| *point < 0.0 || *point > duration) {
        return (vec![], Some("a timestamp falls outside the take duration".into()));
    }
    let missing = samples.iter().any(|point| !times.iter().any(|seen| (point - seen).abs() <= 0.001));
    if missing {
        (vec![qc_defect("timestamp_gap", "clock")], None)
    } else {
        (vec![], None)
    }
}

fn score_full(document: &Value, runner: Option<&Value>) -> Value {
    let core = score_take(document);
    let mut clock: Vec<f64> = match core.get("samples") {
        Some(Value::List(items)) => items.iter().filter_map(|v| as_number_qc(Some(v))).collect(),
        _ => vec![],
    };
    if clock.is_empty() {
        let duration = as_number_qc(document.get("duration_seconds")).unwrap_or(0.0);
        clock = sample_times(duration, &[], 1.6).iter().filter_map(|v| as_number_qc(Some(v))).collect();
    }
    let mut blocks = Vec::new();
    let mut extra = Vec::new();
    for (defects, message) in [vlm(document), identity(document), timestamps(document, &clock)] {
        extra.extend(defects);
        if let Some(message) = message {
            blocks.push(message);
        }
    }
    let (ffmpeg_defects, ffmpeg_message, issued) = ffmpeg(document, runner);
    extra.extend(ffmpeg_defects);
    if let Some(message) = ffmpeg_message.clone() {
        blocks.push(message);
    }
    let mut found = Vec::new();
    if let Some(Value::List(raw)) = core.get("defects") {
        found.extend(raw.iter().filter(|i| i.as_map().is_some()).cloned());
    }
    found.extend(extra);
    let blocked = core.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") || !blocks.is_empty();
    let mut report = core.as_map().cloned().unwrap_or_default();
    map_set(&mut report, "status", Value::Str(if blocked { "NOT_COMPUTABLE" } else { "PROPOSED" }.into()));
    map_set(&mut report, "authority", Value::Str(if blocked { "NOT_COMPUTABLE" } else { "PROPOSED" }.into()));
    map_set(&mut report, "defects", Value::List(found));
    let executed = !issued.is_empty() && ffmpeg_message.is_none();
    if ffmpeg_opted_in(document) {
        let state = if executed { "computed" } else if !issued.is_empty() { "failed" } else { "unavailable" };
        map_set(&mut report, "ffmpeg", Value::Map(vec![
            ("opted_in".into(), Value::Bool(true)),
            ("executed".into(), Value::Bool(executed)),
            ("attempted".into(), Value::Bool(!issued.is_empty())),
            ("state".into(), Value::Str(state.into())),
        ]));
    } else {
        map_set(&mut report, "ffmpeg", Value::Map(vec![
            ("opted_in".into(), Value::Bool(false)),
            ("executed".into(), Value::Bool(executed)),
        ]));
    }
    if !blocks.is_empty() {
        map_set(&mut report, "message", Value::Str(blocks.join("; ")));
    }
    Value::Map(report)
}

fn ffmpeg(document: &Value, runner: Option<&Value>) -> (Vec<Value>, Option<String>, Vec<Value>) {
    if !ffmpeg_opted_in(document) {
        return (vec![], None, vec![]);
    }
    let Some(runner) = runner else {
        return (vec![], Some("ffmpeg was requested and no runner is configured; the command is not executed".into()), vec![]);
    };
    // cut_qa emits commands for a document with a duration. The report records
    // whether the runner ran, not the command text.
    let issued = if document.get("duration_seconds").is_some() || document.get("plan").is_some() {
        vec![Value::Map(vec![("kind".into(), Value::Str("scene_detect".into()))])]
    } else {
        vec![]
    };
    if issued.is_empty() {
        return (vec![], Some("ffmpeg command plan is empty".into()), vec![]);
    }
    let result = runner.get("result").cloned().unwrap_or(Value::Null);
    if result.as_map().is_none() {
        return (vec![], Some("ffmpeg runner returned a non-object".into()), issued);
    }
    let status = result.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status == "NOT_COMPUTABLE" {
        let message = as_text_qc(result.get("message"));
        return (vec![], Some(if message.is_empty() { "ffmpeg runner is not computable".into() } else { message }), issued);
    }
    let keys: Vec<String> = result.as_map().unwrap().iter().map(|(k, _)| k.clone()).collect();
    if !matches!(status, "PROPOSED" | "pass" | "fail") || keys.iter().any(|k| !matches!(k.as_str(), "status" | "defects" | "message")) {
        return (vec![], Some("ffmpeg runner returned an unknown result".into()), issued);
    }
    let Some(Value::List(raw)) = result.get("defects") else {
        return (vec![], Some("ffmpeg runner must return a defects list".into()), issued);
    };
    if (status == "pass" && !raw.is_empty()) || (status == "fail" && raw.is_empty()) {
        return (vec![], Some("ffmpeg runner status contradicts its defects".into()), issued);
    }
    let mut defects = Vec::new();
    for item in raw {
        if item.as_map().is_none() || as_text_qc(item.get("defect_code")).is_empty() {
            return (vec![], Some("ffmpeg runner returned a malformed defect".into()), issued);
        }
        defects.push(qc_defect(&as_text_qc(item.get("defect_code")), "ffmpeg"));
    }
    (defects, None, issued)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") || flag_value(&args, "--call").is_none() {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let document = payload.get("document").cloned().unwrap_or(Value::Map(vec![]));
    let result = match call.as_str() {
        "ffmpeg_opted_in" => Value::Bool(ffmpeg_opted_in(&document)),
        "score_full" => score_full(&document, payload.get("runner")),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
