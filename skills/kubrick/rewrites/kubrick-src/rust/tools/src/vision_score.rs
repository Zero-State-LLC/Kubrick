use crate::value::{as_float_loose, as_number, string_keyed, Value};

pub const HOLD_SECONDS: f64 = 1.6;

pub fn evidence_gap(hold_id: &str, message: &str) -> Value {
    let mut row = Value::object();
    row.set("hold_id", Value::str(hold_id));
    row.set("status", Value::str("NOT_COMPUTABLE"));
    row.set("message", Value::str(message));
    row
}

fn closed(shot_id: &str, message: &str) -> Value {
    let mut r = Value::object();
    r.set("status", Value::str("NOT_COMPUTABLE"));
    r.set("authority", Value::str("NOT_COMPUTABLE"));
    r.set("shot_id", Value::str(shot_id));
    r.set("samples", Value::array());
    r.set("checks", Value::array());
    r.set("defects", Value::array());
    r.set("message", Value::str(message));
    r
}

fn frames(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(string_keyed).collect(),
        _ => Vec::new(),
    }
}

fn cuts(document: &Value) -> Vec<f64> {
    match document.get("cuts") {
        Some(Value::Array(items)) => items.iter().filter_map(|x| as_float_loose(Some(x))).collect(),
        _ => Vec::new(),
    }
}

pub fn sample_times(duration: f64, cuts: &[f64], hold_seconds: f64) -> Vec<f64> {
    if duration <= 0.0 {
        return Vec::new();
    }
    let mut points = vec![0.0, duration / 2.0, duration, hold_seconds.min(duration)];
    for cut in cuts {
        if *cut >= 0.0 && *cut <= duration {
            points.push(*cut);
        }
    }
    let mut rounded: Vec<f64> = points.into_iter().map(|p| (p * 1000.0).round() / 1000.0).collect();
    rounded.sort_by(|a, b| a.partial_cmp(b).unwrap());
    rounded.dedup();
    rounded
}

fn resolve_head_ratio(frame: &Value, subject: &str) -> (Option<f64>, String) {
    let ratio = as_float_loose(frame.get("head_ratio"));
    let source_name = frame
        .get("head_source")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let pose = frame.get("pose_landmarks").and_then(|v| v.as_bool()) == Some(true);
    if pose && source_name == "pose" && ratio.is_some() {
        return (ratio, "pose".into());
    }
    if subject != "human" && source_name == "dome" && ratio.is_some() {
        return (ratio, "dome".into());
    }
    if subject == "human" && pose && ratio.is_some() {
        return (ratio, "pose".into());
    }
    (None, "NOT_COMPUTABLE".into())
}

fn row(hold_id: &str, score: i32, start: Option<f64>, end: Option<f64>, code: Option<&str>, warning: Option<&str>) -> Value {
    let status = if score >= 2 {
        "FAIL"
    } else if score == 1 {
        "MARGINAL"
    } else {
        "PASS"
    };
    let mut found = Value::object();
    found.set("hold_id", Value::str(hold_id));
    found.set("score", Value::Int(score as i64));
    found.set("t_start", opt_num(start));
    found.set("t_end", opt_num(end));
    found.set("status", Value::str(status));
    if score >= 2 {
        if let Some(c) = code {
            found.set("defect_code", Value::str(c));
        }
        if let Some(w) = warning {
            found.set("warning_code", Value::str(w));
        }
    }
    found
}

fn opt_num(v: Option<f64>) -> Value {
    match v {
        Some(n) => Value::Float(n),
        None => Value::Null,
    }
}

fn span(frames: &[Value]) -> (Option<f64>, Option<f64>) {
    let times: Vec<f64> = frames
        .iter()
        .filter_map(|f| as_float_loose(f.get("t")))
        .collect();
    if times.is_empty() {
        (None, None)
    } else {
        (
            Some(times.iter().cloned().fold(f64::INFINITY, f64::min)),
            Some(times.iter().cloned().fold(f64::NEG_INFINITY, f64::max)),
        )
    }
}

fn ratio_score(ratio: f64, low: f64, high: f64) -> i32 {
    if low <= ratio && ratio <= high {
        0
    } else if low - 0.04 <= ratio && ratio <= high + 0.04 {
        1
    } else {
        2
    }
}

fn band(ask: &Value) -> Option<(f64, f64)> {
    let raw = ask.get("head_ratio")?;
    let items = raw.as_array()?;
    if items.len() != 2 {
        return None;
    }
    let low = as_float_loose(Some(&items[0]))?;
    let high = as_float_loose(Some(&items[1]))?;
    if low > high {
        return None;
    }
    Some((low, high))
}

pub fn score_take(document: &Value) -> Value {
    let duration = as_float_loose(document.get("duration_seconds"));
    let shot_id = document
        .get("id")
        .map(|v| v.py_str())
        .unwrap_or_default();
    if duration.is_none() || duration.unwrap() <= 0.0 {
        return closed(&shot_id, "duration_seconds is missing or not positive");
    }
    let duration = duration.unwrap();
    let frames = frames(document.get("frames"));
    if frames.is_empty() {
        return closed(&shot_id, "frames are missing");
    }
    let ask = document
        .get("ask")
        .and_then(string_keyed)
        .unwrap_or_else(Value::object);
    let subject = document
        .get("subject")
        .map(|v| v.py_str())
        .unwrap_or_else(|| "non_human".into());
    let mut checks = Vec::new();
    checks.extend(head(&ask, &frames, &subject));
    checks.extend(crop(&ask, &frames));
    checks.extend(edges(&frames));
    checks.extend(centroids(&frames));
    checks.extend(lights(&ask, &frames));
    checks.extend(hands(&ask, &frames));
    checks.extend(aspect(&ask, &frames));
    checks.extend(lens(&ask, &frames));
    checks.extend(flag(document, "small_motion", "motion", "small_motion", None));
    checks.extend(flag(document, "open_copy", "open", "open_copy", Some("REF_OPEN_COPY")));
    checks.extend(flag(document, "ref_copy", "reference", "ref_copy", None));
    checks.extend(flag(document, "start_hold", "start", "start_hold", Some("START_HOLD")));
    let blocked = checks
        .iter()
        .any(|r| r.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE"));
    let status = if blocked { "NOT_COMPUTABLE" } else { "PROPOSED" };
    let defects: Vec<Value> = checks
        .iter()
        .filter(|r| r.get("score").and_then(|v| v.as_i64()) == Some(2))
        .map(defect)
        .collect();
    let hold = as_float_loose(document.get("hold_seconds")).unwrap_or(HOLD_SECONDS);
    let samples = sample_times(duration, &cuts(document), hold);
    let mut report = Value::object();
    report.set("status", Value::str(status));
    report.set(
        "authority",
        Value::str(if blocked { "NOT_COMPUTABLE" } else { "PROPOSED" }),
    );
    report.set("shot_id", Value::str(shot_id));
    report.set(
        "samples",
        Value::Array(samples.into_iter().map(Value::Float).collect()),
    );
    report.set("checks", Value::Array(checks));
    report.set("defects", Value::Array(defects));
    if document.get("partial").and_then(|v| v.as_bool()) == Some(true) {
        report.set("partial", Value::Bool(true));
    }
    report
}

fn defect(row: &Value) -> Value {
    let mut found = Value::object();
    found.set("hold_id", row.get("hold_id").cloned().unwrap_or(Value::Null));
    found.set("score", Value::Int(2));
    found.set("t_start", row.get("t_start").cloned().unwrap_or(Value::Null));
    found.set("t_end", row.get("t_end").cloned().unwrap_or(Value::Null));
    found.set(
        "defect_code",
        row.get("defect_code").cloned().unwrap_or(Value::Null),
    );
    if let Some(Value::Str(w)) = row.get("warning_code") {
        found.set("warning_code", Value::str(w));
    }
    found
}

fn head(ask: &Value, frames: &[Value], subject: &str) -> Vec<Value> {
    let move_ = ask.get("move").and_then(|v| v.as_str()).unwrap_or("");
    let push = ["push-in", "pull-out"].contains(&move_.trim());
    let band = band(ask);
    if band.is_none() && !push {
        return Vec::new();
    }
    let Some((low, high)) = band else {
        return vec![evidence_gap("head_size", "push or pull has no head_ratio band")];
    };
    let mut measured = Vec::new();
    for frame in frames {
        let (ratio, source) = resolve_head_ratio(frame, subject);
        let Some(ratio) = ratio else {
            return vec![evidence_gap(
                "head_size",
                "head ratio is not computable from pose or the dome",
            )];
        };
        measured.push((as_float_loose(frame.get("t")), ratio, source));
    }
    let start = measured[0].0;
    let end = measured.last().unwrap().0;
    let last = measured.last().unwrap();
    let score = ratio_score(last.1, low, high);
    let code = if push && score >= 2 {
        Some("push_drift")
    } else if score >= 2 {
        Some("head_ratio")
    } else {
        None
    };
    let mut r = row(
        "head_size",
        score,
        if score != 0 { last.0 } else { start },
        end,
        code,
        None,
    );
    r.set("head_source", Value::str(&last.2));
    vec![r]
}

fn crop(ask: &Value, frames: &[Value]) -> Vec<Value> {
    let crop = ask.get("crop").and_then(|v| v.as_str()).unwrap_or("");
    if crop.trim() != "knees_up" {
        return Vec::new();
    }
    let (start, end) = span(frames);
    let mut visible = Vec::new();
    for frame in frames {
        match frame.get("ankles_visible").and_then(|v| v.as_bool()) {
            Some(b) => visible.push(b),
            None => return vec![evidence_gap("crop", "ankles_visible is missing")],
        }
    }
    if visible.iter().any(|v| *v) {
        vec![row("crop", 2, start, end, Some("crop_line"), None)]
    } else {
        vec![row("crop", 0, start, end, None, None)]
    }
}

fn edges(frames: &[Value]) -> Vec<Value> {
    if !frames.iter().any(|f| f.has("edge_cut")) {
        return Vec::new();
    }
    let (start, end) = span(frames);
    for frame in frames {
        match frame.get("edge_cut").and_then(|v| v.as_bool()) {
            Some(true) => return vec![row("edge", 2, start, end, Some("edge_cut"), None)],
            Some(false) => {}
            None => return vec![evidence_gap("edge", "edge_cut is missing")],
        }
    }
    vec![row("edge", 0, start, end, None, None)]
}

fn centroids(frames: &[Value]) -> Vec<Value> {
    if !frames.iter().any(|f| f.has("subject_centroid")) {
        return Vec::new();
    }
    let (start, end) = span(frames);
    let mut off = false;
    for frame in frames {
        let Some(raw) = frame.get("subject_centroid").and_then(|v| v.as_array()) else {
            return vec![evidence_gap("centroid", "subject_centroid is missing")];
        };
        if raw.len() != 2 {
            return vec![evidence_gap("centroid", "subject_centroid is missing")];
        }
        let x = as_float_loose(Some(&raw[0]));
        let y = as_float_loose(Some(&raw[1]));
        match (x, y) {
            (Some(x), Some(y)) => {
                if x < 0.18 || x > 0.82 || y < 0.12 || y > 0.88 {
                    off = true;
                }
            }
            _ => return vec![evidence_gap("centroid", "subject_centroid is missing")],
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
        Some(Value::Array(items)) => Some(items.iter().filter_map(string_keyed).collect()),
        _ => None,
    }
}

fn lights(ask: &Value, frames: &[Value]) -> Vec<Value> {
    let asked = light_rows(ask.get("lights")).unwrap_or_default();
    if asked.is_empty() {
        return Vec::new();
    }
    let (start, end) = span(frames);
    let mut checks = Vec::new();
    for spec in asked {
        let region = spec.get("region").and_then(|v| v.as_str());
        let want = spec.get("emitting").and_then(|v| v.as_bool());
        let (Some(region), Some(want)) = (region, want) else {
            return vec![evidence_gap("light", "light ask is incomplete")];
        };
        let mut seen: Option<bool> = None;
        for frame in frames {
            let Some(rows) = light_rows(frame.get("lights")) else {
                return vec![evidence_gap(region, "light measurement is missing")];
            };
            for r in rows {
                if r.get("region").and_then(|v| v.as_str()) != Some(region) {
                    continue;
                }
                match r.get("emitting").and_then(|v| v.as_bool()) {
                    Some(b) => seen = Some(b),
                    None => return vec![evidence_gap(region, "light measurement is missing")],
                }
            }
        }
        let Some(seen) = seen else {
            return vec![evidence_gap(region, "light measurement is missing")];
        };
        let score = if seen != want { 2 } else { 0 };
        checks.push(row(
            region,
            score,
            start,
            end,
            if score == 2 { Some("light_emitter") } else { None },
            None,
        ));
    }
    checks
}

fn hands(ask: &Value, frames: &[Value]) -> Vec<Value> {
    let want = ask.get("hands").and_then(|v| v.as_str()).unwrap_or("");
    if want.trim().is_empty() {
        return Vec::new();
    }
    let (start, end) = span(frames);
    for frame in frames {
        let got = frame.get("hands").and_then(|v| v.as_str()).unwrap_or("");
        if got.trim().is_empty() {
            return vec![evidence_gap("hands", "hands measurement is missing")];
        }
        if got.trim() != want.trim() {
            return vec![row("hands", 2, start, end, Some("material"), None)];
        }
    }
    vec![row("hands", 0, start, end, None, None)]
}

fn aspect(ask: &Value, frames: &[Value]) -> Vec<Value> {
    let want = ask.get("aspect").and_then(|v| v.as_str()).unwrap_or("");
    if want.trim().is_empty() {
        return Vec::new();
    }
    let (start, end) = span(frames);
    for frame in frames {
        let got = frame.get("aspect").and_then(|v| v.as_str()).unwrap_or("");
        if got.trim().is_empty() {
            return vec![evidence_gap("aspect", "aspect is missing")];
        }
        if got.trim() != want.trim() {
            return vec![row("aspect", 2, start, end, Some("aspect"), None)];
        }
    }
    vec![row("aspect", 0, start, end, None, None)]
}

fn lens(ask: &Value, frames: &[Value]) -> Vec<Value> {
    if !ask.has("lens_side") {
        return Vec::new();
    }
    let (start, end) = span(frames);
    for frame in frames {
        let got = frame.get("lens_side").and_then(|v| v.as_str()).unwrap_or("");
        if got.trim().is_empty() {
            return vec![evidence_gap("lens", "lens_side is missing")];
        }
        if got.trim() == "flipped" {
            return vec![row("lens", 2, start, end, Some("lens_side"), None)];
        }
    }
    vec![row("lens", 0, start, end, None, None)]
}

fn flag(document: &Value, key: &str, hold_id: &str, code: &str, warning: Option<&str>) -> Vec<Value> {
    if !document.has(key) {
        return Vec::new();
    }
    let frames = frames(document.get("frames"));
    let (start, end) = span(&frames);
    match document.get(key).and_then(|v| v.as_bool()) {
        None => vec![evidence_gap(hold_id, &format!("{} is not a boolean", key))],
        Some(true) => vec![row(hold_id, 2, start, end, Some(code), warning)],
        Some(false) => vec![row(hold_id, 0, start, end, None, None)],
    }
}

pub fn case_of(document: &Value, case_id: &str) -> Option<Value> {
    for item in frames(document.get("cases")) {
        if item.get("id").map(|v| v.py_str()).unwrap_or_default() == case_id {
            return Some(item);
        }
    }
    if document.get("id").map(|v| v.py_str()).unwrap_or_default() == case_id {
        return Some(document.clone());
    }
    None
}

pub fn failed(report: &Value) -> bool {
    let rows = if let Some(items) = report.as_array() {
        items.to_vec()
    } else {
        vec![report.clone()]
    };
    rows.iter()
        .any(|item| item.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE"))
}

#[allow(dead_code)]
fn _n(v: Option<&Value>) -> Option<f64> {
    as_number(v)
}
