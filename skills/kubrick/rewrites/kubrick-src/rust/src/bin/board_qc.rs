use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_mapping, write_text};
use kubrick_ports::json;
use kubrick_ports::value::{as_float_loose, string_keyed, Value};
use kubrick_ports::vision_score::{evidence_gap, score_take};

fn main() {
    let args = Args::parse(&[], &[]);
    let Some(input) = args.get("--input") else {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    };
    let document = match load_mapping(input) {
        Ok(v) => v,
        Err(e) => {
            println!(
                "{}",
                json::dumps_indent2(&{
                    let mut o = Value::object();
                    o.set("status", Value::str("NOT_COMPUTABLE"));
                    o.set("message", Value::str(e));
                    o
                })
            );
            std::process::exit(2);
        }
    };
    let mut chosen = document.clone();
    if let Some(case) = args.get("--case") {
        match find_case(&document, case) {
            Some(found) => chosen = found,
            None => {
                println!(
                    "{}",
                    json::dumps_indent2(&{
                        let mut o = Value::object();
                        o.set("status", Value::str("NOT_COMPUTABLE"));
                        o.set("message", Value::str("case is missing"));
                        o
                    })
                );
                std::process::exit(2);
            }
        }
    }
    let report = score_board(&chosen);
    let text = json::dumps_indent2(&report);
    if let Some(out) = args.get("--out") {
        let _ = write_text(out, &(text.clone() + "\n"));
    }
    println!("{}", text);
    std::process::exit(
        if report.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
            2
        } else {
            0
        },
    );
}

fn find_case(document: &Value, case_id: &str) -> Option<Value> {
    for item in rows(document.get("cases")) {
        if item.get("id").map(|v| v.py_str()).unwrap_or_default() == case_id {
            return Some(item);
        }
    }
    None
}

fn rows(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter(|x| matches!(x, Value::Object(_)))
            .cloned()
            .collect(),
        _ => Vec::new(),
    }
}

fn one(value: Option<&Value>) -> Value {
    rows(value).into_iter().next().unwrap_or_else(Value::object)
}

fn measured(frame: &Value) -> Value {
    if let Some(Value::Object(_)) = frame.get("board_measurements") {
        return frame.get("board_measurements").cloned().unwrap();
    }
    let mut out = Value::object();
    if let Some(items) = frame.as_object() {
        for (k, v) in items {
            if k != "board_measurements" {
                out.set(k, v.clone());
            }
        }
    }
    out
}

fn score_board(document: &Value) -> Value {
    let frame = one(document.get("frames"));
    let measured = measured(&frame);
    let ask = document
        .get("ask")
        .and_then(string_keyed)
        .or_else(|| frame.get("ask").and_then(string_keyed))
        .unwrap_or_else(Value::object);
    let mut take_in = Value::object();
    take_in.set(
        "id",
        document
            .get("id")
            .cloned()
            .or_else(|| frame.get("frame_id").cloned())
            .unwrap_or(Value::str("board")),
    );
    take_in.set("duration_seconds", Value::Int(1));
    take_in.set(
        "subject",
        document
            .get("subject")
            .cloned()
            .unwrap_or(Value::str("non_human")),
    );
    take_in.set("ask", ask.clone());
    take_in.set("frames", Value::Array(vec![measured.clone()]));
    take_in.set(
        "ref_copy",
        Value::Bool(measured.get("ref_copy").and_then(|v| v.as_bool()) == Some(true)),
    );
    let take = score_take(&take_in);
    let extra = extra_checks(&ask, &measured);
    let mut defects = defects_of(take.get("defects"));
    defects.extend(
        extra
            .iter()
            .filter(|r| r.get("score").and_then(|v| v.as_i64()) == Some(2))
            .cloned(),
    );
    let mut checks = rows(take.get("checks"));
    checks.extend(extra.clone());
    let missing = checks
        .iter()
        .any(|r| r.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE"));
    let status = if missing { "NOT_COMPUTABLE" } else { "PROPOSED" };
    let mut report = Value::object();
    report.set("status", Value::str(status));
    report.set(
        "authority",
        Value::str(if missing { "NOT_COMPUTABLE" } else { "PROPOSED" }),
    );
    report.set(
        "shot_id",
        take.get("shot_id").cloned().unwrap_or(Value::Null),
    );
    report.set("checks", Value::Array(checks));
    report.set("defects", Value::Array(defects));
    report
}

fn defects_of(value: Option<&Value>) -> Vec<Value> {
    let mut found = Vec::new();
    for mut row in rows(value) {
        let code = row.get("defect_code").and_then(|v| v.as_str()).unwrap_or("");
        if code == "edge_cut" {
            row.set("warning_code", Value::str("EDGE_CUT"));
            row.set("blocks", Value::Bool(false));
        } else if code == "ref_copy" {
            row.set("warning_code", Value::str("PREV_BOARD_REF_COPY"));
        } else if code == "crop_line" {
            row.set("blocks", Value::Bool(true));
        }
        found.push(row);
    }
    found
}

fn extra_checks(ask: &Value, measured: &Value) -> Vec<Value> {
    let mut rows = Vec::new();
    rows.extend(band(ask, measured, "headroom_frac", "headroom"));
    rows.extend(band(ask, measured, "eyeline_y", "eyeline"));
    rows.extend(safe(measured));
    rows.extend(tilt(ask, measured));
    rows.extend(flag_off(measured, "lead_room_ok", "lead_room", "lead_room"));
    rows.extend(axis(measured));
    rows.extend(brightness(ask, measured));
    rows.extend(text(ask, measured));
    rows.extend(count(ask, measured));
    rows.extend(turn(measured));
    rows
}

fn band(ask: &Value, measured: &Value, key: &str, hold_id: &str) -> Vec<Value> {
    let Some(raw) = ask.get(key).and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    if raw.len() != 2 {
        return Vec::new();
    }
    let low = as_float_loose(Some(&raw[0]));
    let high = as_float_loose(Some(&raw[1]));
    let value = as_float_loose(measured.get(key));
    match (low, high, value) {
        (Some(low), Some(high), Some(value)) => {
            let score = if low <= value && value <= high { 0 } else { 2 };
            vec![defect_row(
                hold_id,
                score,
                if score == 2 { Some(key) } else { None },
                None,
            )]
        }
        _ => vec![evidence_gap(hold_id, &format!("{} is missing", key))],
    }
}

fn safe(measured: &Value) -> Vec<Value> {
    if !measured.has("face_point") {
        return Vec::new();
    }
    let Some(raw) = measured.get("face_point").and_then(|v| v.as_array()) else {
        return vec![evidence_gap("safe_zone", "face_point is missing")];
    };
    if raw.len() != 2 {
        return vec![evidence_gap("safe_zone", "face_point is missing")];
    }
    let x = as_float_loose(Some(&raw[0]));
    let y = as_float_loose(Some(&raw[1]));
    match (x, y) {
        (Some(x), Some(y)) => {
            let inside = 0.13 <= x && x <= 0.87 && 0.115 <= y && y <= 0.748;
            vec![defect_row(
                "safe_zone",
                if inside { 0 } else { 2 },
                if inside { None } else { Some("safe_zone") },
                if inside {
                    None
                } else {
                    Some("SAFE_ZONE_VIOLATION")
                },
            )]
        }
        _ => vec![evidence_gap("safe_zone", "face_point is missing")],
    }
}

fn tilt(ask: &Value, measured: &Value) -> Vec<Value> {
    if !measured.has("horizon_tilt") {
        return Vec::new();
    }
    let limit = as_float_loose(ask.get("horizon_tilt_max")).unwrap_or(2.0);
    let Some(value) = as_float_loose(measured.get("horizon_tilt")) else {
        return vec![evidence_gap("horizon", "horizon_tilt is missing")];
    };
    let score = if value.abs() > limit { 2 } else { 0 };
    vec![defect_row(
        "horizon",
        score,
        if score == 2 { Some("horizon_tilt") } else { None },
        None,
    )]
}

fn flag_off(measured: &Value, key: &str, hold_id: &str, code: &str) -> Vec<Value> {
    if !measured.has(key) {
        return Vec::new();
    }
    match measured.get(key).and_then(|v| v.as_bool()) {
        Some(true) => vec![defect_row(hold_id, 0, None, None)],
        Some(false) => vec![defect_row(hold_id, 2, Some(code), None)],
        None => vec![evidence_gap(hold_id, &format!("{} is missing", key))],
    }
}

fn axis(measured: &Value) -> Vec<Value> {
    if !measured.has("axis_crossed") {
        return Vec::new();
    }
    let Some(crossed) = measured.get("axis_crossed").and_then(|v| v.as_bool()) else {
        return vec![evidence_gap("axis", "axis_crossed is missing")];
    };
    let bridged = measured.get("axis_bridge").and_then(|v| v.as_bool()) == Some(true);
    let score = if crossed && !bridged { 2 } else { 0 };
    vec![defect_row(
        "axis",
        score,
        if score == 2 { Some("screen_dir_180") } else { None },
        None,
    )]
}

fn brightness(ask: &Value, measured: &Value) -> Vec<Value> {
    if !measured.has("brightness") && !ask.has("brightness_max") {
        return Vec::new();
    }
    let limit = as_float_loose(ask.get("brightness_max"));
    let value = as_float_loose(measured.get("brightness"));
    match (limit, value) {
        (Some(limit), Some(value)) => {
            let score = if value > limit { 2 } else { 0 };
            vec![defect_row(
                "brightness",
                score,
                if score == 2 { Some("brightness") } else { None },
                None,
            )]
        }
        _ => vec![evidence_gap("brightness", "brightness is missing")],
    }
}

fn text(ask: &Value, measured: &Value) -> Vec<Value> {
    if !ask.has("text_render") && !measured.has("text_present") {
        return Vec::new();
    }
    let Some(present) = measured.get("text_present").and_then(|v| v.as_bool()) else {
        return vec![evidence_gap("text", "text_present is missing")];
    };
    let allowed = ask.get("text_render").and_then(|v| v.as_bool()) == Some(true);
    let score = if present && !allowed { 2 } else { 0 };
    vec![defect_row(
        "text",
        score,
        if score == 2 { Some("text_render") } else { None },
        None,
    )]
}

fn count(ask: &Value, measured: &Value) -> Vec<Value> {
    if !ask.has("char_count") && !measured.has("char_count") {
        return Vec::new();
    }
    let want = ask.get("char_count");
    let got = measured.get("char_count");
    if matches!(want, Some(Value::Bool(_))) || matches!(got, Some(Value::Bool(_))) {
        return vec![evidence_gap("characters", "char_count is missing")];
    }
    match (want.and_then(|v| v.as_i64()), got.and_then(|v| v.as_i64())) {
        (Some(w), Some(g)) => {
            let score = if g == w { 0 } else { 2 };
            vec![defect_row(
                "characters",
                score,
                if score == 2 { Some("char_count") } else { None },
                None,
            )]
        }
        _ => vec![evidence_gap("characters", "char_count is missing")],
    }
}

fn turn(measured: &Value) -> Vec<Value> {
    if measured.get("asymmetry_locked").and_then(|v| v.as_bool()) != Some(true) {
        return Vec::new();
    }
    let Some(pose) = measured.get("pose").and_then(|v| v.as_str()) else {
        return vec![evidence_gap("asymmetry", "pose is missing")];
    };
    let risk = ["three_quarter", "three_quarter_l", "three_quarter_r"].contains(&pose.trim());
    vec![defect_row(
        "asymmetry",
        if risk { 2 } else { 0 },
        if risk { Some("asymmetry_turn") } else { None },
        if risk {
            Some("ASYMMETRY_TURN_RISK")
        } else {
            None
        },
    )]
}

fn defect_row(hold_id: &str, score: i32, code: Option<&str>, warning: Option<&str>) -> Value {
    let mut row = Value::object();
    row.set("hold_id", Value::str(hold_id));
    row.set("score", Value::Int(score as i64));
    row.set("t_start", Value::Float(0.0));
    row.set("t_end", Value::Float(0.0));
    row.set("status", Value::str(if score >= 2 { "FAIL" } else { "PASS" }));
    if score >= 2 {
        if let Some(code) = code {
            row.set("defect_code", Value::str(code));
            let warn = warning.unwrap_or(match code {
                "edge_cut" => "EDGE_CUT",
                "safe_zone" => "SAFE_ZONE_VIOLATION",
                "ref_copy" => "PREV_BOARD_REF_COPY",
                "asymmetry_turn" => "ASYMMETRY_TURN_RISK",
                other => other,
            });
            row.set("warning_code", Value::str(warn));
            if code == "crop_line" || code == "safe_zone" {
                row.set("blocks", Value::Bool(true));
            }
        }
    }
    row
}
