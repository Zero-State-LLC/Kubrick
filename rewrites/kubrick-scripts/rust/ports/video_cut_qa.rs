include!("../common.rs");
include!("../schema.rs");
include!("../path_safety.rs");
include!("../caps_lookup.rs");
include!("../retime_core.rs");
include!("../prep_core.rs");
include!("../yaml_print.rs");

const MAE_FILTER: &str = "[1:v][0:v]scale2ref[ref][cut];[cut][ref]blend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG";

fn help_text() -> &'static str {
    "usage: video_cut_qa.py [-h] --input INPUT [--provider PROVIDER]\n                       [--takes TAKES] [--take SHOT=TAKE_ID] [--output OUTPUT]\n                       [--accept-clock-delta] [--final FINAL]\n                       [--scene-threshold SCENE_THRESHOLD]\n                       [--tolerance TOLERANCE]\n\nPROPOSED ffmpeg cut QA commands (prep only)\n\noptions:\n  -h, --help            show this help message and exit\n  --input INPUT         storyboard plan (YAML/JSON)\n  --provider PROVIDER\n  --takes TAKES\n  --take SHOT=TAKE_ID\n  --output OUTPUT\n  --accept-clock-delta\n  --final FINAL\n  --scene-threshold SCENE_THRESHOLD\n  --tolerance TOLERANCE\n"
}

fn usage_line() -> &'static str {
    "usage: video_cut_qa.py [-h] --input INPUT [--provider PROVIDER]\n                       [--takes TAKES] [--take SHOT=TAKE_ID] [--output OUTPUT]\n                       [--accept-clock-delta] [--final FINAL]\n                       [--scene-threshold SCENE_THRESHOLD]\n                       [--tolerance TOLERANCE]\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("{}", usage_line());
    eprintln!("video_cut_qa.py: error: {message}");
    std::process::exit(2);
}

fn shlex_quote(text: &str) -> String {
    if text.is_empty() {
        return "''".into();
    }
    let safe = text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'@' | b'%' | b'+' | b'=' | b':' | b',' | b'.' | b'/' | b'-' | b'_'));
    if safe {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', "'\"'\"'"))
    }
}

fn grab(final_path: &str, at: f64, name: &str) -> String {
    format!(
        "ffmpeg -hide_banner -ss {at:.3} -i {} -frames:v 1 {}",
        shlex_quote(final_path),
        shlex_quote(name)
    )
}

fn cut_qa(document: &Value, plan: &Value, final_path: &str, threshold: f64, tolerance: f64) -> Value {
    let rows = match timeline(plan) {
        Ok(rows) => rows,
        Err(err) => return closed("cut-qa", "EDIT_PLAN_INVALID", &err),
    };
    let cuts: Vec<f64> = rows.iter().skip(1).map(|row| as_number(row.get("start")).unwrap_or(0.0)).collect();
    let mut expected = Vec::new();
    let mut commands = Vec::new();
    for (i, at) in cuts.iter().enumerate() {
        let index = i + 1;
        expected.push(Value::Map(vec![
            ("index".into(), Value::Int(index as i64)),
            ("at_seconds".into(), Value::Float(*at)),
            ("tolerance_seconds".into(), Value::Float(tolerance)),
        ]));
        for (suffix, t) in [("before", at - 0.04), ("after", at + 0.04)] {
            commands.push(Value::Map(vec![
                ("kind".into(), Value::Str("frame_grab".into())),
                ("at".into(), Value::Float(t)),
                ("command".into(), Value::Str(grab(final_path, t, &format!("cut-{index:02}-{suffix}.png")))),
            ]));
        }
    }
    let scene = format!(
        "ffmpeg -hide_banner -i {} -filter:v \"select='gt(scene,{threshold})',showinfo\" -f null -",
        shlex_quote(final_path)
    );
    commands.push(Value::Map(vec![
        ("kind".into(), Value::Str("scene_detect".into())),
        ("threshold".into(), Value::Float(threshold)),
        ("cuts".into(), Value::List(cuts.iter().map(|c| Value::Float(*c)).collect())),
        ("tolerance".into(), Value::Float(tolerance)),
        ("command".into(), Value::Str(scene)),
    ]));
    for frame in frames_of(document) {
        let asset = frame.get("start_frame").and_then(|s| s.get("asset")).and_then(|v| v.as_str()).unwrap_or("");
        if asset.is_empty() {
            continue;
        }
        let Some(row) = rows.iter().find(|row| frame_label_matches(&frame, row.get("shot").unwrap_or(&Value::Null))) else { continue };
        let at = as_number(row.get("start")).unwrap_or(0.0);
        let command = format!(
            "ffmpeg -hide_banner -ss {at:.3} -i {} -i {} -frames:v 1 -lavfi \"{MAE_FILTER}\" -f null -",
            shlex_quote(final_path),
            shlex_quote(asset)
        );
        commands.push(Value::Map(vec![
            ("kind".into(), Value::Str("start_frame_mae".into())),
            ("shot".into(), row.get("shot").cloned().unwrap_or(Value::Null)),
            ("at".into(), Value::Float(at)),
            ("asset".into(), Value::Str(asset.into())),
            ("command".into(), Value::Str(command)),
        ]));
    }
    Value::Map(vec![
        ("status".into(), Value::Str("PROPOSED".into())),
        ("authority".into(), Value::Str("PROPOSED".into())),
        ("executes".into(), Value::Bool(false)),
        ("final_clock".into(), plan.get("final_clock").cloned().unwrap_or(Value::Null)),
        ("expected_cuts".into(), Value::List(expected)),
        ("commands".into(), Value::List(commands)),
        ("acceptance".into(), Value::Map(vec![
            ("scene_cut_tolerance_seconds".into(), Value::Float(tolerance)),
            ("start_frame_mae_max".into(), Value::Float(8.0)),
            ("start_frame_mae_label".into(), Value::Str("INFERRED".into())),
        ])),
    ])
}

struct Args {
    input: Option<String>,
    provider: String,
    takes: Option<String>,
    take: Vec<String>,
    output: Option<String>,
    accept: bool,
    final_path: String,
    threshold: f64,
    tolerance: f64,
}

fn parse_float(flag: &str, raw: &str) -> f64 {
    raw.parse().unwrap_or_else(|_| usage_error(&format!("argument {flag}: invalid float value: '{raw}'")))
}

fn parse_cli(argv: &[String]) -> Args {
    let mut parsed = Args {
        input: None,
        provider: "keyframe".into(),
        takes: None,
        take: Vec::new(),
        output: None,
        accept: false,
        final_path: "final.mp4".into(),
        threshold: 0.3,
        tolerance: 0.1,
    };
    let mut i = 1;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "-h" || arg == "--help" {
            print!("{}", help_text());
            std::process::exit(0);
        }
        if arg == "--surface-action" {
            i += 1;
            if i >= argv.len() {
                usage_error("argument --surface-action: expected one argument");
            }
            i += 1;
            continue;
        }
        let (flag, inline) = if let Some(rest) = arg.strip_prefix("--") {
            if let Some((name, value)) = rest.split_once('=') {
                (format!("--{name}"), Some(value.to_string()))
            } else {
                (arg.clone(), None)
            }
        } else {
            usage_error(&format!("unrecognized arguments: {arg}"));
        };
        let mut take_value = |name: &str| -> String {
            if let Some(value) = inline.clone() {
                return value;
            }
            i += 1;
            if i >= argv.len() {
                usage_error(&format!("argument {name}: expected one argument"));
            }
            argv[i].clone()
        };
        match flag.as_str() {
            "--input" => parsed.input = Some(take_value("--input")),
            "--provider" => parsed.provider = take_value("--provider"),
            "--takes" => parsed.takes = Some(take_value("--takes")),
            "--take" => parsed.take.push(take_value("--take")),
            "--output" => parsed.output = Some(take_value("--output")),
            "--final" => parsed.final_path = take_value("--final"),
            "--scene-threshold" => parsed.threshold = parse_float("--scene-threshold", &take_value("--scene-threshold")),
            "--tolerance" => parsed.tolerance = parse_float("--tolerance", &take_value("--tolerance")),
            "--accept-clock-delta" => {
                if inline.is_some() {
                    usage_error("argument --accept-clock-delta: ignored explicit argument");
                }
                parsed.accept = true;
            }
            other => {
                if parsed.input.is_none() {
                    usage_error("the following arguments are required: --input");
                }
                usage_error(&format!("unrecognized arguments: {other}"));
            }
        }
        i += 1;
    }
    if parsed.input.is_none() {
        usage_error("the following arguments are required: --input");
    }
    parsed
}

fn main() {
    let argv = args();
    let parsed = parse_cli(&argv);
    let input = parsed.input.clone().unwrap();
    let prepared = prepare(&input, &parsed.provider, parsed.takes.as_deref(), &parsed.take, parsed.accept);
    let code = match prepared {
        Err(payload) => emit_payload(parsed.output.as_deref(), "cut-qa", payload),
        Ok((document, plan)) => {
            let payload = cut_qa(&document, &plan, &parsed.final_path, parsed.threshold, parsed.tolerance);
            emit_payload(parsed.output.as_deref(), "cut-qa", payload)
        }
    };
    std::process::exit(code);
}
