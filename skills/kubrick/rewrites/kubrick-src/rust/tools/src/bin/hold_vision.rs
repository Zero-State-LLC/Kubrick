use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_structured, write_text};
use kubrick_ports::json;
use kubrick_ports::png::{file_sha256, isolate_subject, load_rgb, RgbImage};
use kubrick_ports::value::Value;
use std::collections::HashMap;
use std::path::Path;

struct Hold {
    hold_id: String,
    question: String,
    expect: String,
    judge: Option<String>,
}

struct Frame {
    label: String,
    t: Option<f64>,
    image: RgbImage,
    sha256: String,
}

fn main() {
    let args = Args::parse(&["--markdown"], &["--frame", "--judge"]);
    let result = run(&args);
    match result {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("hold vision: ERROR: {}", e);
            std::process::exit(2);
        }
    }
}

fn run(args: &Args) -> Result<i32, String> {
    let holds_path = args.get("--holds").ok_or("the following arguments are required: --holds")?;
    let holds = read_holds(holds_path)?;
    let frames_spec = args.all("--frame");
    if frames_spec.is_empty() {
        return Err("at least one --frame is required".into());
    }
    let crop = args.get_or("--crop", "subject") == "subject";
    let mut frames = Vec::new();
    for spec in frames_spec {
        frames.push(load_frame(&spec, crop)?);
    }
    let answers = args
        .get("--answers")
        .map(|s| s.to_string())
        .or_else(|| std::env::var("KUBRICK_BOARD_JUDGE_ANSWERS").ok().filter(|s| !s.is_empty()));
    let judge = resolve_judge(answers.as_deref())?;
    let mut routes = HashMap::new();
    for spec in args.all("--judge") {
        let (name, j) = parse_judge_route(&spec)?;
        routes.insert(name, j);
    }
    let report = judge_holds(&holds, &frames, &judge, &routes);
    let text = json::dumps_indent2(&report);
    if let Some(out) = args.get("--out") {
        write_text(out, &(text.clone() + "\n"))?;
    }
    if args.flag("--markdown") {
        println!("{}", markdown(&report));
    } else {
        println!("{}", text);
    }
    let fail = report
        .get("counts")
        .and_then(|c| c.get("fail"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let unverified = report
        .get("counts")
        .and_then(|c| c.get("unverified"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    Ok(if fail > 0 || unverified > 0 { 1 } else { 0 })
}

fn read_holds(path: &str) -> Result<Vec<Hold>, String> {
    let raw = load_structured(path)?;
    parse_holds(&raw)
}

fn parse_holds(raw: &Value) -> Result<Vec<Hold>, String> {
    let rows = if raw.is_object() {
        raw.get("holds")
    } else {
        Some(raw)
    };
    let Some(Value::Array(rows)) = rows else {
        return Err("holds must be a list".into());
    };
    let mut holds = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in rows {
        if !row.is_object() {
            return Err("each hold must be an object".into());
        }
        let hold_id = row.get("hold_id").map(|v| v.py_str()).unwrap_or_default().trim().to_string();
        let question = row.get("question").map(|v| v.py_str()).unwrap_or_default().trim().to_string();
        let expect = row
            .get("expect")
            .map(|v| v.py_str())
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if hold_id.is_empty() || question.is_empty() || !["yes", "no"].contains(&expect.as_str()) {
            return Err(format!(
                "hold needs hold_id, question, and expect yes|no: {}",
                json::dumps(row, 0, false, true, true)
            ));
        }
        if !seen.insert(hold_id.clone()) {
            return Err(format!("duplicate hold_id '{}'", hold_id));
        }
        let judge = row
            .get("judge")
            .map(|v| v.py_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        holds.push(Hold {
            hold_id,
            question,
            expect,
            judge,
        });
    }
    if holds.is_empty() {
        return Err("no holds".into());
    }
    Ok(holds)
}

fn load_frame(spec: &str, use_crop: bool) -> Result<Frame, String> {
    let mut parts = spec.splitn(3, '=');
    let label = parts.next().unwrap_or("");
    let t_text = parts.next();
    let path = parts.next();
    let (Some(t_text), Some(path)) = (t_text, path) else {
        return Err(format!(
            "--frame must be LABEL=T=PATH (T may be empty): '{}'",
            spec
        ));
    };
    if label.is_empty() || path.is_empty() {
        return Err(format!(
            "--frame must be LABEL=T=PATH (T may be empty): '{}'",
            spec
        ));
    }
    let t = if t_text.trim().is_empty() {
        None
    } else {
        let v: f64 = t_text.parse().map_err(|_| "frame timestamp must be finite and nonnegative")?;
        if !v.is_finite() || v < 0.0 {
            return Err("frame timestamp must be finite and nonnegative".into());
        }
        Some(v)
    };
    let mut image = load_rgb(path)?;
    if use_crop {
        image = isolate_subject(&image, None).image;
    }
    Ok(Frame {
        label: label.to_string(),
        t,
        image,
        sha256: file_sha256(path)?,
    })
}

struct Judge {
    name: String,
    answers: Option<Value>,
}

fn resolve_judge(answers: Option<&str>) -> Result<Judge, String> {
    if let Some(path) = answers {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot load recorded judge answers: {}", e))?;
        let raw = json::parse(&text).map_err(|e| format!("cannot load recorded judge answers: {}", e))?;
        let table = raw.get("answers").cloned();
        if table.as_ref().map(|v| v.is_object()) != Some(true) {
            return Err("recorded judge answers need an 'answers' object".into());
        }
        return Ok(Judge {
            name: "recorded".into(),
            answers: table,
        });
    }
    let url = std::env::var("KUBRICK_BOARD_VLM_URL").unwrap_or_default();
    if url.trim().is_empty() {
        return Err("no local vision-language model is configured (KUBRICK_BOARD_VLM_URL)".into());
    }
    Err("live loopback VLM was not compared".into())
}

fn parse_judge_route(spec: &str) -> Result<(String, Judge), String> {
    let Some((name, rest)) = spec.split_once('=') else {
        return Err("missing '=' in judge spec".into());
    };
    let name = name.trim();
    if name.is_empty() {
        return Err("empty NAME in judge spec".into());
    }
    let Some((kind, value)) = rest.split_once(':') else {
        return Err("missing ':' after '=' in judge spec".into());
    };
    if value.is_empty() {
        return Err("empty VALUE in judge spec".into());
    }
    match kind.trim().to_ascii_lowercase().as_str() {
        "answers" => Ok((name.to_string(), resolve_judge(Some(value))?)),
        "vlm" => Err("live loopback VLM was not compared".into()),
        other => Err(format!("unknown KIND: '{}'", other)),
    }
}

fn parse_answer(text: &str) -> String {
    let cleaned = text.trim().to_ascii_lowercase().replace('.', " ").replace(',', " ");
    let first = cleaned.split_whitespace().next().unwrap_or("");
    let first = first.trim_matches(|c| c == '"' || c == '\'' || c == '*');
    if first == "yes" || first == "no" {
        first.to_string()
    } else {
        "unknown".into()
    }
}

fn ask(judge: &Judge, frame: &Frame, question: &str) -> String {
    let Some(table) = &judge.answers else {
        return "unavailable".into();
    };
    let Some(rows) = table.get(&frame.sha256) else {
        return "unavailable".into();
    };
    match rows.get(question).and_then(|v| v.as_str()) {
        Some(a) => parse_answer(a),
        None => "unavailable".into(),
    }
}

fn frame_verdict(answer: &str, expect: &str) -> &'static str {
    if answer != "yes" && answer != "no" {
        "unverified"
    } else if answer == expect {
        "pass"
    } else {
        "fail"
    }
}

fn hold_verdict(verdicts: &[String]) -> &'static str {
    if verdicts.is_empty() || verdicts.iter().any(|v| v == "unverified") {
        "unverified"
    } else if verdicts.iter().all(|v| v == "pass") {
        "pass"
    } else if verdicts.iter().all(|v| v == "fail") {
        "fail"
    } else {
        "borderline"
    }
}

fn judge_holds(holds: &[Hold], frames: &[Frame], judge: &Judge, routes: &HashMap<String, Judge>) -> Value {
    let mut rows = Vec::new();
    for hold in holds {
        let hold_judge = if let Some(name) = &hold.judge {
            routes.get(name)
        } else {
            Some(judge)
        };
        let mut per_frame = Vec::new();
        for frame in frames {
            let answer = match hold_judge {
                None => "unrouted".into(),
                Some(j) => ask(j, frame, &hold.question),
            };
            let mut item = Value::object();
            item.set("frame", Value::str(&frame.label));
            item.set("t", frame.t.map(Value::Float).unwrap_or(Value::Null));
            item.set("answer", Value::str(&answer));
            item.set("verdict", Value::str(frame_verdict(&answer, &hold.expect)));
            per_frame.push(item);
        }
        let verdicts: Vec<String> = per_frame
            .iter()
            .map(|i| i.get("verdict").unwrap().py_str())
            .collect();
        let verdict = hold_verdict(&verdicts);
        let failing: Vec<f64> = per_frame
            .iter()
            .filter(|i| i.get("verdict").and_then(|v| v.as_str()) == Some("fail"))
            .filter_map(|i| i.get("t").and_then(|v| v.as_f64()))
            .collect();
        let mut row = Value::object();
        row.set("hold_id", Value::str(&hold.hold_id));
        row.set("question", Value::str(&hold.question));
        row.set("expect", Value::str(&hold.expect));
        row.set(
            "judge",
            Value::str(
                hold_judge
                    .map(|j| j.name.clone())
                    .unwrap_or_else(|| hold.judge.clone().unwrap_or_default()),
            ),
        );
        row.set("verdict", Value::str(verdict));
        row.set("frames", Value::Array(per_frame));
        row.set(
            "failed_samples",
            Value::Array(failing.iter().copied().map(Value::Float).collect()),
        );
        row.set(
            "t_start",
            failing.iter().cloned().reduce(f64::min).map(Value::Float).unwrap_or(Value::Null),
        );
        row.set(
            "t_end",
            failing.iter().cloned().reduce(f64::max).map(Value::Float).unwrap_or(Value::Null),
        );
        rows.push(row);
    }
    let mut counts = Value::object();
    for name in ["pass", "fail", "borderline", "unverified"] {
        counts.set(
            name,
            Value::Int(rows.iter().filter(|r| r.get("verdict").and_then(|v| v.as_str()) == Some(name)).count() as i64),
        );
    }
    let mut report = Value::object();
    report.set("authority", Value::str("PROPOSED"));
    report.set("judge", Value::str(&judge.name));
    report.set(
        "frames",
        Value::Array(
            frames
                .iter()
                .map(|f| {
                    let mut o = Value::object();
                    o.set("frame", Value::str(&f.label));
                    o.set("t", f.t.map(Value::Float).unwrap_or(Value::Null));
                    o.set("sha256", Value::str(&f.sha256));
                    o
                })
                .collect(),
        ),
    );
    report.set("holds", Value::Array(rows.clone()));
    report.set("counts", counts);
    report.set("vlm", take_qc_verdict(&rows));
    report
}

fn take_qc_verdict(rows: &[Value]) -> Value {
    let failed: Vec<&Value> = rows
        .iter()
        .filter(|r| r.get("verdict").and_then(|v| v.as_str()) == Some("fail"))
        .collect();
    if !failed.is_empty() {
        let status = if rows
            .iter()
            .any(|r| r.get("verdict").and_then(|v| v.as_str()) == Some("unverified"))
        {
            "not_computable"
        } else {
            "fail"
        };
        let defects: Vec<Value> = failed
            .iter()
            .map(|row| {
                let mut d = Value::object();
                d.set("hold_id", row.get("hold_id").cloned().unwrap_or(Value::Null));
                d.set("defect_code", Value::str("VLM_HOLD_FAIL"));
                d.set("t_start", row.get("t_start").cloned().unwrap_or(Value::Null));
                d.set("t_end", row.get("t_end").cloned().unwrap_or(Value::Null));
                d.set(
                    "failed_samples",
                    row.get("failed_samples").cloned().unwrap_or_else(Value::array),
                );
                d
            })
            .collect();
        let mut o = Value::object();
        o.set("status", Value::str(status));
        o.set("defects", Value::Array(defects));
        return o;
    }
    if rows
        .iter()
        .any(|r| r.get("verdict").and_then(|v| v.as_str()) == Some("unverified"))
    {
        let mut o = Value::object();
        o.set("status", Value::str("not_computable"));
        return o;
    }
    let mut o = Value::object();
    o.set("status", Value::str("pass"));
    o
}

fn markdown(report: &Value) -> String {
    let mut lines = vec![
        "| Hold | Expect | Verdict | Answers |".to_string(),
        "|---|---|---|---|".to_string(),
    ];
    if let Some(Value::Array(holds)) = report.get("holds") {
        for row in holds {
            let answers = row
                .get("frames")
                .and_then(|v| v.as_array())
                .map(|frames| {
                    frames
                        .iter()
                        .map(|f| {
                            format!(
                                "{}: {}",
                                f.get("frame").map(|v| v.py_str()).unwrap_or_default(),
                                f.get("answer").map(|v| v.py_str()).unwrap_or_default()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            lines.push(format!(
                "| {} | {} | {} | {} |",
                row.get("hold_id").map(|v| v.py_str()).unwrap_or_default(),
                row.get("expect").map(|v| v.py_str()).unwrap_or_default(),
                row.get("verdict").map(|v| v.py_str()).unwrap_or_default(),
                answers
            ));
        }
    }
    lines.join("\n")
}

#[allow(dead_code)]
fn _p() {
    let _ = Path::new(".");
}
