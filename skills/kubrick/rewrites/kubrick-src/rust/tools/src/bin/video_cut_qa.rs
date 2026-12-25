use kubrick_ports::cli::Args;
use kubrick_ports::value::{as_number, Value};
use kubrick_ports::video_prep::{closed, emit, frame_label_matches, frames_of, prepare, timeline, Prepared};

fn shlex_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "@%+=:,./-_".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    }
}

fn grab(final_path: &str, at: f64, name: &str) -> String {
    format!(
        "ffmpeg -hide_banner -ss {:.3} -i {} -frames:v 1 {}",
        at,
        shlex_quote(final_path),
        shlex_quote(name)
    )
}

fn main() {
    let args = Args::parse(&["--accept-clock-delta"], &["--take"]);
    let Some(input) = args.get("--input") else {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    };
    let prepared = prepare(
        input,
        args.get_or("--provider", "keyframe"),
        args.get("--takes"),
        &args.all("--take"),
        args.flag("--accept-clock-delta"),
        None,
    );
    match prepared {
        Prepared::Closed(p) => std::process::exit(emit(args.get("--output"), "cut-qa", p)),
        Prepared::Ready(document, plan) => {
            let payload = cut_qa(
                &document,
                &plan,
                args.get_or("--final", "final.mp4"),
                args.get("--scene-threshold")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0.3),
                args.get("--tolerance")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0.1),
            );
            std::process::exit(emit(args.get("--output"), "cut-qa", payload));
        }
    }
}

fn cut_qa(document: &Value, plan: &Value, final_path: &str, threshold: f64, tolerance: f64) -> Value {
    let rows = match timeline(plan) {
        Ok(r) => r,
        Err(e) => return closed("cut-qa", "EDIT_PLAN_INVALID", &e),
    };
    let cuts: Vec<f64> = rows
        .iter()
        .skip(1)
        .map(|r| as_number(r.get("start")).unwrap_or(0.0))
        .collect();
    let mut expected = Vec::new();
    let mut commands = Vec::new();
    for (i, at) in cuts.iter().enumerate() {
        let index = i + 1;
        let mut exp = Value::object();
        exp.set("index", Value::Int(index as i64));
        exp.set("at_seconds", Value::Float(*at));
        exp.set("tolerance_seconds", Value::Float(tolerance));
        expected.push(exp);
        for (suffix, t) in [("before", at - 0.04), ("after", at + 0.04)] {
            let mut cmd = Value::object();
            cmd.set("kind", Value::str("frame_grab"));
            cmd.set("at", Value::Float(t));
            cmd.set(
                "command",
                Value::str(grab(final_path, t, &format!("cut-{:02}-{}.png", index, suffix))),
            );
            commands.push(cmd);
        }
    }
    let scene = format!(
        "ffmpeg -hide_banner -i {} -filter:v \"select='gt(scene,{})',showinfo\" -f null -",
        shlex_quote(final_path),
        threshold
    );
    let mut scene_cmd = Value::object();
    scene_cmd.set("kind", Value::str("scene_detect"));
    scene_cmd.set("threshold", Value::Float(threshold));
    scene_cmd.set(
        "cuts",
        Value::Array(cuts.iter().copied().map(Value::Float).collect()),
    );
    scene_cmd.set("tolerance", Value::Float(tolerance));
    scene_cmd.set("command", Value::str(scene));
    commands.push(scene_cmd);
    commands.extend(start_frame_commands(document, &rows, final_path));
    let mut payload = Value::object();
    payload.set("status", Value::str("PROPOSED"));
    payload.set("authority", Value::str("PROPOSED"));
    payload.set("executes", Value::Bool(false));
    payload.set(
        "final_clock",
        plan.get("final_clock").cloned().unwrap_or(Value::Null),
    );
    payload.set("expected_cuts", Value::Array(expected));
    payload.set("commands", Value::Array(commands));
    let mut acc = Value::object();
    acc.set("scene_cut_tolerance_seconds", Value::Float(tolerance));
    acc.set("start_frame_mae_max", Value::Float(8.0));
    acc.set("start_frame_mae_label", Value::str("INFERRED"));
    payload.set("acceptance", acc);
    payload
}

fn start_frame_commands(document: &Value, rows: &[Value], final_path: &str) -> Vec<Value> {
    const MAE: &str = "[1:v][0:v]scale2ref[ref][cut];[cut][ref]blend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG";
    let mut commands = Vec::new();
    for frame in frames_of(document) {
        let asset = frame
            .get("start_frame")
            .and_then(|s| s.get("asset"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if asset.is_empty() {
            continue;
        }
        let row = rows.iter().find(|r| frame_label_matches(&frame, r.get("shot")));
        let Some(row) = row else { continue };
        let at = as_number(row.get("start")).unwrap_or(0.0);
        let command = format!(
            "ffmpeg -hide_banner -ss {:.3} -i {} -i {} -frames:v 1 -lavfi \"{}\" -f null -",
            at,
            shlex_quote(final_path),
            shlex_quote(asset),
            MAE
        );
        let mut cmd = Value::object();
        cmd.set("kind", Value::str("start_frame_mae"));
        cmd.set("shot", row.get("shot").cloned().unwrap_or(Value::Null));
        cmd.set("at", Value::Float(at));
        cmd.set("asset", Value::str(asset));
        cmd.set("command", Value::str(command));
        commands.push(cmd);
    }
    commands
}
