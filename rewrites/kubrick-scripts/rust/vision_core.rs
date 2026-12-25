fn as_number_qc(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) if n.is_finite() => Some(*n),
        _ => None,
    }
}

fn py_round3(n: f64) -> f64 {
    let scaled = n * 1000.0;
    let floor = scaled.floor();
    let frac = scaled - floor;
    let rounded = if (frac - 0.5).abs() < 1e-9 {
        if (floor as i64) % 2 == 0 { floor } else { floor + 1.0 }
    } else if frac > 0.5 {
        floor + 1.0
    } else {
        floor
    };
    rounded / 1000.0
}

fn num_json(n: f64) -> Value {
    if n.fract() == 0.0 && n.is_finite() && n.abs() < 1e15 {
        Value::Float(n)
    } else {
        Value::Float(n)
    }
}

fn frames_of_qc(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::List(items)) => items.iter().filter(|i| i.as_map().is_some()).cloned().collect(),
        _ => vec![],
    }
}

fn cuts_of(document: &Value) -> Vec<f64> {
    match document.get("cuts") {
        Some(Value::List(items)) => items.iter().filter_map(|i| as_number_qc(Some(i))).collect(),
        _ => vec![],
    }
}

fn sample_times(duration: f64, cuts: &[f64], hold: f64) -> Vec<Value> {
    if duration <= 0.0 {
        return vec![];
    }
    let mut points = vec![0.0, duration / 2.0, duration, hold.min(duration)];
    for cut in cuts {
        if *cut >= 0.0 && *cut <= duration {
            points.push(*cut);
        }
    }
    let mut rounded: Vec<f64> = points.into_iter().map(py_round3).collect();
    rounded.sort_by(|a, b| a.partial_cmp(b).unwrap());
    rounded.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    rounded.into_iter().map(num_json).collect()
}

fn span(frames: &[Value]) -> (Option<f64>, Option<f64>) {
    let times: Vec<f64> = frames.iter().filter_map(|f| as_number_qc(f.get("t"))).collect();
    if times.is_empty() {
        (None, None)
    } else {
        (Some(times.iter().cloned().fold(f64::INFINITY, f64::min)), Some(times.iter().cloned().fold(f64::NEG_INFINITY, f64::max)))
    }
}

fn opt_num(value: Option<f64>) -> Value {
    match value {
        Some(n) => num_json(n),
        None => Value::Null,
    }
}

fn row(hold_id: &str, score: i64, start: Option<f64>, end: Option<f64>, code: Option<&str>, warning: Option<&str>) -> Value {
    let status = if score >= 2 { "FAIL" } else if score == 1 { "MARGINAL" } else { "PASS" };
    let mut found = vec![
        ("hold_id".into(), Value::Str(hold_id.into())),
        ("score".into(), Value::Int(score)),
        ("t_start".into(), opt_num(start)),
        ("t_end".into(), opt_num(end)),
        ("status".into(), Value::Str(status.into())),
    ];
    if score >= 2 {
        if let Some(code) = code {
            found.push(("defect_code".into(), Value::Str(code.into())));
        }
        if let Some(warning) = warning {
            found.push(("warning_code".into(), Value::Str(warning.into())));
        }
    }
    Value::Map(found)
}

fn evidence_gap(hold_id: &str, message: &str) -> Value {
    Value::Map(vec![
        ("hold_id".into(), Value::Str(hold_id.into())),
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("message".into(), Value::Str(message.into())),
    ])
}

fn defect_of(row: &Value) -> Value {
    let mut found = vec![
        ("hold_id".into(), row.get("hold_id").cloned().unwrap_or(Value::Null)),
        ("score".into(), Value::Int(2)),
        ("t_start".into(), row.get("t_start").cloned().unwrap_or(Value::Null)),
        ("t_end".into(), row.get("t_end").cloned().unwrap_or(Value::Null)),
        ("defect_code".into(), row.get("defect_code").cloned().unwrap_or(Value::Null)),
    ];
    if let Some(Value::Str(warning)) = row.get("warning_code") {
        found.push(("warning_code".into(), Value::Str(warning.clone())));
    }
    Value::Map(found)
}

fn ratio_score(ratio: f64, low: f64, high: f64) -> i64 {
    if ratio >= low && ratio <= high {
        0
    } else if ratio >= low - 0.04 && ratio <= high + 0.04 {
        1
    } else {
        2
    }
}

fn band(ask: &Value) -> Option<(f64, f64)> {
    let raw = ask.get("head_ratio")?;
    let Value::List(items) = raw else { return None };
    if items.len() != 2 {
        return None;
    }
    let low = as_number_qc(Some(&items[0]))?;
    let high = as_number_qc(Some(&items[1]))?;
    if low > high { None } else { Some((low, high)) }
}

fn resolve_head_ratio(frame: &Value, subject: &str) -> (Option<f64>, String) {
    let ratio = as_number_qc(frame.get("head_ratio"));
    let source = frame.get("head_source").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let pose = matches!(frame.get("pose_landmarks"), Some(Value::Bool(true)));
    if pose && source == "pose" && ratio.is_some() {
        return (ratio, "pose".into());
    }
    if subject != "human" && source == "dome" && ratio.is_some() {
        return (ratio, "dome".into());
    }
    if subject == "human" && pose && ratio.is_some() {
        return (ratio, "pose".into());
    }
    (None, "NOT_COMPUTABLE".into())
}

fn closed_qc(shot_id: &str, message: &str) -> Value {
    Value::Map(vec![
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("authority".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("shot_id".into(), Value::Str(shot_id.into())),
        ("samples".into(), Value::List(vec![])),
        ("checks".into(), Value::List(vec![])),
        ("defects".into(), Value::List(vec![])),
        ("message".into(), Value::Str(message.into())),
    ])
}

fn score_take(document: &Value) -> Value {
    let duration = as_number_qc(document.get("duration_seconds"));
    let shot = document.get("id").map(py_str).unwrap_or_default();
    let Some(duration) = duration.filter(|d| *d > 0.0) else {
        return closed_qc(&shot, "duration_seconds is missing or not positive");
    };
    let frames = frames_of_qc(document.get("frames"));
    if frames.is_empty() {
        return closed_qc(&shot, "frames are missing");
    }
    let ask = document.get("ask").filter(|v| v.as_map().is_some()).cloned().unwrap_or(Value::Map(vec![]));
    let subject = document.get("subject").map(py_str).filter(|s| !s.is_empty()).unwrap_or_else(|| "non_human".into());
    let mut checks = Vec::new();
    checks.extend(head_checks(&ask, &frames, &subject));
    checks.extend(crop_checks(&ask, &frames));
    checks.extend(edge_checks(&frames));
    checks.extend(centroid_checks(&frames));
    checks.extend(light_checks(&ask, &frames));
    checks.extend(hands_checks(&ask, &frames));
    checks.extend(aspect_checks(&ask, &frames));
    checks.extend(lens_checks(&ask, &frames));
    checks.extend(flag_check(document, "small_motion", "motion", "small_motion", None));
    checks.extend(flag_check(document, "open_copy", "open", "open_copy", Some("REF_OPEN_COPY")));
    checks.extend(flag_check(document, "ref_copy", "reference", "ref_copy", None));
    checks.extend(flag_check(document, "start_hold", "start", "start_hold", Some("START_HOLD")));
    let blocked = checks.iter().any(|row| row.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE"));
    let defects: Vec<Value> = checks.iter().filter(|row| matches!(row.get("score"), Some(Value::Int(2)))).map(defect_of).collect();
    let hold = as_number_qc(document.get("hold_seconds")).unwrap_or(1.6);
    let mut report = vec![
        ("status".into(), Value::Str(if blocked { "NOT_COMPUTABLE" } else { "PROPOSED" }.into())),
        ("authority".into(), Value::Str(if blocked { "NOT_COMPUTABLE" } else { "PROPOSED" }.into())),
        ("shot_id".into(), Value::Str(shot)),
        ("samples".into(), Value::List(sample_times(duration, &cuts_of(document), hold))),
        ("checks".into(), Value::List(checks)),
        ("defects".into(), Value::List(defects)),
    ];
    if matches!(document.get("partial"), Some(Value::Bool(true))) {
        report.push(("partial".into(), Value::Bool(true)));
    }
    Value::Map(report)
}

fn head_checks(ask: &Value, frames: &[Value], subject: &str) -> Vec<Value> {
    let push = ask.get("move").and_then(|v| v.as_str()).map(|s| matches!(s.trim(), "push-in" | "pull-out")).unwrap_or(false);
    let band = band(ask);
    if band.is_none() && !push {
        return vec![];
    }
    let Some((low, high)) = band else {
        return vec![evidence_gap("head_size", "push or pull has no head_ratio band")];
    };
    let mut measured = Vec::new();
    for frame in frames {
        let (ratio, source) = resolve_head_ratio(frame, subject);
        let Some(ratio) = ratio else {
            return vec![evidence_gap("head_size", "head ratio is not computable from pose or the dome")];
        };
        measured.push((as_number_qc(frame.get("t")), ratio, source));
    }
    let start = measured[0].0;
    let end = measured[measured.len() - 1].0;
    let score = ratio_score(measured[measured.len() - 1].1, low, high);
    let code = if push && score >= 2 { Some("push_drift") } else if score >= 2 { Some("head_ratio") } else { None };
    let mut found = row("head_size", score, if score == 0 { start } else { end }, end, code, None);
    if let Value::Map(map) = &mut found {
        map.push(("head_source".into(), Value::Str(measured[measured.len() - 1].2.clone())));
    }
    vec![found]
}

fn crop_checks(ask: &Value, frames: &[Value]) -> Vec<Value> {
    if ask.get("crop").and_then(|v| v.as_str()).map(|s| s.trim()) != Some("knees_up") {
        return vec![];
    }
    let (start, end) = span(frames);
    let mut any = false;
    for frame in frames {
        match frame.get("ankles_visible") {
            Some(Value::Bool(flag)) => any |= *flag,
            _ => return vec![evidence_gap("crop", "ankles_visible is missing")],
        }
    }
    if any {
        vec![row("crop", 2, start, end, Some("crop_line"), None)]
    } else {
        vec![row("crop", 0, start, end, None, None)]
    }
}

fn edge_checks(frames: &[Value]) -> Vec<Value> {
    if !frames.iter().any(|f| f.get("edge_cut").is_some()) {
        return vec![];
    }
    let (start, end) = span(frames);
    for frame in frames {
        match frame.get("edge_cut") {
            Some(Value::Bool(true)) => return vec![row("edge", 2, start, end, Some("edge_cut"), None)],
            Some(Value::Bool(false)) => {}
            _ => return vec![evidence_gap("edge", "edge_cut is missing")],
        }
    }
    vec![row("edge", 0, start, end, None, None)]
}

fn centroid_checks(frames: &[Value]) -> Vec<Value> {
    if !frames.iter().any(|f| f.get("subject_centroid").is_some()) {
        return vec![];
    }
    let (start, end) = span(frames);
    let mut off = false;
    for frame in frames {
        let Some(Value::List(raw)) = frame.get("subject_centroid") else {
            return vec![evidence_gap("centroid", "subject_centroid is missing")];
        };
        if raw.len() != 2 {
            return vec![evidence_gap("centroid", "subject_centroid is missing")];
        }
        let (Some(x), Some(y)) = (as_number_qc(Some(&raw[0])), as_number_qc(Some(&raw[1]))) else {
            return vec![evidence_gap("centroid", "subject_centroid is missing")];
        };
        if x < 0.18 || x > 0.82 || y < 0.12 || y > 0.88 {
            off = true;
        }
    }
    if off {
        vec![row("centroid", 2, start, end, Some("subject_centroid"), None)]
    } else {
        vec![row("centroid", 0, start, end, None, None)]
    }
}

fn light_rows(value: Option<&Value>) -> Option<Vec<Value>> {
    match value {
        Some(Value::List(items)) => Some(items.iter().filter(|i| i.as_map().is_some()).cloned().collect()),
        _ => None,
    }
}

fn light_checks(ask: &Value, frames: &[Value]) -> Vec<Value> {
    let Some(asked) = light_rows(ask.get("lights")).filter(|rows| !rows.is_empty()) else { return vec![] };
    let (start, end) = span(frames);
    let mut checks = Vec::new();
    for spec in asked {
        let region = spec.get("region").and_then(|v| v.as_str());
        let want = spec.get("emitting");
        let (Some(region), Some(Value::Bool(want))) = (region, want) else {
            return vec![evidence_gap("light", "light ask is incomplete")];
        };
        let mut seen: Option<bool> = None;
        for frame in frames {
            let Some(rows) = light_rows(frame.get("lights")) else {
                return vec![evidence_gap(region, "light measurement is missing")];
            };
            for item in rows {
                if item.get("region").and_then(|v| v.as_str()) != Some(region) {
                    continue;
                }
                match item.get("emitting") {
                    Some(Value::Bool(flag)) => seen = Some(*flag),
                    _ => return vec![evidence_gap(region, "light measurement is missing")],
                }
            }
        }
        let Some(seen) = seen else {
            return vec![evidence_gap(region, "light measurement is missing")];
        };
        let score = if seen != *want { 2 } else { 0 };
        checks.push(row(region, score, start, end, if score == 2 { Some("light_emitter") } else { None }, None));
    }
    checks
}

fn text_field_qc(value: Option<&Value>) -> Option<String> {
    value.and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn hands_checks(ask: &Value, frames: &[Value]) -> Vec<Value> {
    let Some(want) = text_field_qc(ask.get("hands")) else { return vec![] };
    let (start, end) = span(frames);
    for frame in frames {
        let Some(got) = text_field_qc(frame.get("hands")) else {
            return vec![evidence_gap("hands", "hands measurement is missing")];
        };
        if got != want {
            return vec![row("hands", 2, start, end, Some("material"), None)];
        }
    }
    vec![row("hands", 0, start, end, None, None)]
}

fn aspect_checks(ask: &Value, frames: &[Value]) -> Vec<Value> {
    let Some(want) = text_field_qc(ask.get("aspect")) else { return vec![] };
    let (start, end) = span(frames);
    for frame in frames {
        let Some(got) = text_field_qc(frame.get("aspect")) else {
            return vec![evidence_gap("aspect", "aspect is missing")];
        };
        if got != want {
            return vec![row("aspect", 2, start, end, Some("aspect"), None)];
        }
    }
    vec![row("aspect", 0, start, end, None, None)]
}

fn lens_checks(ask: &Value, frames: &[Value]) -> Vec<Value> {
    if ask.get("lens_side").is_none() {
        return vec![];
    }
    let (start, end) = span(frames);
    for frame in frames {
        let Some(got) = text_field_qc(frame.get("lens_side")) else {
            return vec![evidence_gap("lens", "lens_side is missing")];
        };
        if got == "flipped" {
            return vec![row("lens", 2, start, end, Some("lens_side"), None)];
        }
    }
    vec![row("lens", 0, start, end, None, None)]
}

fn flag_check(document: &Value, key: &str, hold_id: &str, code: &str, warning: Option<&str>) -> Vec<Value> {
    if document.get(key).is_none() {
        return vec![];
    }
    let frames = frames_of_qc(document.get("frames"));
    let (start, end) = span(&frames);
    match document.get(key) {
        Some(Value::Bool(true)) => vec![row(hold_id, 2, start, end, Some(code), warning)],
        Some(Value::Bool(false)) => vec![row(hold_id, 0, start, end, None, None)],
        _ => vec![evidence_gap(hold_id, &format!("{key} is not a boolean"))],
    }
}

fn case_of(document: &Value, case_id: &str) -> Option<Value> {
    for item in frames_of_qc(document.get("cases")) {
        if item.get("id").map(py_str).unwrap_or_default() == case_id {
            return Some(item);
        }
    }
    if document.get("id").map(py_str).unwrap_or_default() == case_id {
        Some(document.clone())
    } else {
        None
    }
}
