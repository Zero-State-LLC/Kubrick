use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_mapping, write_text};
use kubrick_ports::json;
use kubrick_ports::sha256;
use kubrick_ports::value::Value;
use kubrick_ports::yaml;
use std::fs;
use std::path::Path;

fn main() {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        print!("{}", closed_loop_help());
        return;
    }
    let args = Args::parse(&[], &[]);
    for req in [
        "--expected",
        "--observation-input",
        "--source-graph-id",
        "--frame-id",
        "--out",
    ] {
        if args.get(req).is_none() {
            eprintln!("the following arguments are required: {}", req);
            std::process::exit(2);
        }
    }
    let out = args.get("--out").unwrap();
    let _ = fs::create_dir_all(out);
    let observation_path = format!("{}/visual-observation.yaml", out);
    let fidelity_path = format!("{}/visual-fidelity-report.json", out);
    let correction_path = format!("{}/visual-correction-packet.yaml", out);
    let loop_path = format!("{}/closed-loop-qa-receipt.yaml", out);

    let observation = match normalize(
        args.get("--observation-input").unwrap(),
        args.get("--source-graph-id").unwrap(),
        args.get("--frame-id").unwrap(),
        args.get_or("--observer", "human"),
        args.get_or("--method", "manual"),
        args.get("--confidence")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1.0),
    ) {
        Ok(v) => v,
        Err(e) => {
            let mut receipt = Value::object();
            receipt.set("status", Value::str("NOT_COMPUTABLE"));
            receipt.set("stage", Value::str("normalize"));
            receipt.set("errors", Value::Array(vec![Value::str(e)]));
            let text = yaml::dump(&receipt);
            let _ = write_text(&loop_path, &text);
            print!("{}", text);
            println!();
            std::process::exit(1);
        }
    };
    let _ = write_text(&observation_path, &yaml::dump(&observation));
    let expected = load_mapping(args.get("--expected").unwrap()).unwrap_or_else(|_| Value::object());
    let report = compare(&expected, &observation);
    let _ = write_text(&fidelity_path, &json::dumps_indent2(&report));
    if report.get("overall_status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        let mut receipt = Value::object();
        receipt.set("status", Value::str("NOT_COMPUTABLE"));
        receipt.set("stage", Value::str("compare"));
        receipt.set("report", report.clone());
        receipt.set("differential", differential_scores(&report));
        let mut auth = Value::object();
        auth.set("automatic_intent_change_allowed", Value::Bool(false));
        receipt.set("authority", auth);
        let text = yaml::dump(&receipt);
        let _ = write_text(&loop_path, &text);
        print!("{}", text);
        println!();
        std::process::exit(1);
    }
    let correction = build_correction(&report);
    let _ = write_text(&correction_path, &yaml::dump(&correction));
    let mut governance = Value::Null;
    if let Some(prev) = args.get("--previous-report") {
        let gov = govern(
            prev,
            &fidelity_path,
            args.get("--iteration")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1),
        );
        let gov_path = format!("{}/correction-iteration-receipt.yaml", out);
        let _ = write_text(&gov_path, &yaml::dump(&gov));
        governance = gov;
    }
    let differential = differential_scores(&report);
    let status = report
        .get("overall_status")
        .and_then(|v| v.as_str())
        .unwrap_or("REVISE")
        .to_string();
    let mut artifacts = Value::object();
    artifacts.set("observation", Value::str(&observation_path));
    artifacts.set("fidelity_report", Value::str(&fidelity_path));
    artifacts.set("correction_packet", Value::str(&correction_path));
    artifacts.set(
        "governance",
        if governance.is_null() {
            Value::Null
        } else {
            Value::str(format!("{}/correction-iteration-receipt.yaml", out))
        },
    );
    let mut authority = Value::object();
    authority.set("state", Value::str("OBSERVATION"));
    authority.set("canonical_symbolic_intent_mutable", Value::Bool(false));
    authority.set("automatic_corpus_change_allowed", Value::Bool(false));
    let mut receipt = Value::object();
    receipt.set("schema_version", Value::str("1.0.0"));
    receipt.set("status", Value::str(&status));
    receipt.set(
        "source_graph_id",
        Value::str(args.get("--source-graph-id").unwrap()),
    );
    receipt.set("frame_id", Value::str(args.get("--frame-id").unwrap()));
    receipt.set(
        "pipeline",
        Value::Array(vec![
            Value::str("generate_or_observe"),
            Value::str("vision_summary_or_normalize"),
            Value::str("re_encode_observation"),
            Value::str("differential_scoring"),
        ]),
    );
    receipt.set("artifacts", artifacts);
    receipt.set("differential", differential);
    receipt.set(
        "mismatches",
        report.get("mismatches").cloned().unwrap_or_else(Value::array),
    );
    receipt.set("governance", governance);
    receipt.set("authority", authority);
    let id = sha256::sha256_hex(json::dumps_canonical(&receipt).as_bytes());
    receipt.set("receipt_id", Value::str(&id[..16]));
    let text = yaml::dump(&receipt);
    let _ = write_text(&loop_path, &text);
    print!("{}", text);
    println!();
    std::process::exit(if status == "PASS" { 0 } else { 1 });
}

fn normalize(
    input: &str,
    graph: &str,
    frame: &str,
    observer: &str,
    method: &str,
    confidence: f64,
) -> Result<Value, String> {
    let raw = load_mapping(input)?;
    let observed_src = raw.get("observed").cloned().unwrap_or_else(|| raw.clone());
    let mut normalized = Value::object();
    normalized.set(
        "geometry",
        list_or_empty(observed_src.get("geometry")),
    );
    normalized.set(
        "node_states",
        map_or_empty(
            observed_src
                .get("node_states")
                .or_else(|| observed_src.get("states")),
        ),
    );
    normalized.set(
        "motif_ownership",
        map_or_empty(
            observed_src
                .get("motif_ownership")
                .or_else(|| observed_src.get("ownership")),
        ),
    );
    normalized.set(
        "object_states",
        map_or_empty(
            observed_src
                .get("object_states")
                .or_else(|| observed_src.get("objects")),
        ),
    );
    normalized.set(
        "light_states",
        map_or_empty(
            observed_src
                .get("light_states")
                .or_else(|| observed_src.get("lighting")),
        ),
    );
    normalized.set(
        "material_states",
        map_or_empty(
            observed_src
                .get("material_states")
                .or_else(|| observed_src.get("materials")),
        ),
    );
    normalized.set("residue", list_or_empty(observed_src.get("residue")));
    normalized.set(
        "convergence_sites",
        list_or_empty(
            observed_src
                .get("convergence_sites")
                .or_else(|| observed_src.get("convergence")),
        ),
    );
    let conf = if confidence < 0.0 {
        Value::Int(0)
    } else if confidence > 1.0 {
        Value::Int(1)
    } else if confidence == 0.0 {
        Value::Int(0)
    } else if confidence == 1.0 {
        Value::Int(1)
    } else {
        Value::Float(confidence)
    };
    let mut payload = Value::object();
    payload.set("schema_version", Value::str("1.0.0"));
    payload.set("source_graph_id", Value::str(graph));
    payload.set("frame_id", Value::str(frame));
    payload.set("observed", normalized);
    payload.set("confidence", conf);
    payload.set(
        "ambiguities",
        list_or_empty(raw.get("ambiguities")),
    );
    let mut prov = Value::object();
    prov.set("observer", Value::str(observer));
    prov.set("method", Value::str(method));
    prov.set("model", Value::Null);
    payload.set("provenance", prov);
    let id = sha256::sha256_hex(json::dumps_canonical(&payload).as_bytes());
    payload.set("observation_id", Value::str(&id[..16]));
    Ok(payload)
}

fn list_or_empty(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Array(_)) => v.unwrap().clone(),
        _ => Value::array(),
    }
}
fn map_or_empty(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Object(_)) => v.unwrap().clone(),
        _ => Value::object(),
    }
}

fn set_score(expected: Option<&Value>, observed: Option<&Value>) -> (f64, Vec<String>) {
    let e: std::collections::BTreeSet<String> = expected
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|x| x.py_str().trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let o: std::collections::BTreeSet<String> = observed
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|x| x.py_str().trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if e.is_empty() {
        return (1.0, Vec::new());
    }
    let missing: Vec<String> = e.difference(&o).cloned().collect();
    let score = ((e.len() - missing.len()) as f64 / e.len() as f64 * 10000.0).round() / 10000.0;
    (score, missing)
}

fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Str(s) => format!("'{}'", s.replace('\'', "\\'")),
        other => other.py_str(),
    }
}

fn map_score(expected: Option<&Value>, observed: Option<&Value>) -> (f64, Vec<(String, Value, Value)>) {
    let Some(Value::Object(items)) = expected else {
        return (1.0, Vec::new());
    };
    if items.is_empty() {
        return (1.0, Vec::new());
    }
    let mut mismatches = Vec::new();
    for (k, v) in items {
        let obs = observed.and_then(|o| o.get(k)).cloned().unwrap_or(Value::Null);
        if &obs != v {
            mismatches.push((k.clone(), v.clone(), obs));
        }
    }
    let score = ((items.len() - mismatches.len()) as f64 / items.len() as f64 * 10000.0).round() / 10000.0;
    (score, mismatches)
}

fn status_of(score: f64) -> &'static str {
    if score >= 0.9 {
        "PASS"
    } else if score >= 0.7 {
        "WARN"
    } else {
        "FAIL"
    }
}

fn compare(expected: &Value, observation: &Value) -> Value {
    if expected.get("graph_id") != observation.get("source_graph_id") {
        let mut dims = Value::object();
        for k in [
            "geometry",
            "state",
            "ownership",
            "object",
            "light",
            "material",
            "residue",
            "convergence",
            "continuity",
        ] {
            let mut d = Value::object();
            d.set("score", Value::Int(0));
            d.set("status", Value::str("NOT_COMPUTABLE"));
            d.set("evidence", Value::array());
            dims.set(k, d);
        }
        let mut mm = Value::object();
        mm.set("dimension", Value::str("continuity"));
        mm.set("code", Value::str("GRAPH_ID_MISMATCH"));
        mm.set(
            "expected",
            expected.get("graph_id").cloned().unwrap_or(Value::Null),
        );
        mm.set(
            "observed",
            observation
                .get("source_graph_id")
                .cloned()
                .unwrap_or(Value::Null),
        );
        mm.set("severity", Value::str("critical"));
        let mut corr = Value::object();
        corr.set("preserve", Value::array());
        corr.set("change", Value::array());
        corr.set(
            "prohibit",
            Value::Array(vec![Value::str("do not change source graph identity")]),
        );
        let mut r = Value::object();
        r.set("schema_version", Value::str("1.0.0"));
        r.set("report_id", Value::str("graph-mismatch"));
        r.set(
            "source_graph_id",
            expected
                .get("graph_id")
                .cloned()
                .unwrap_or(Value::str("unknown")),
        );
        r.set(
            "frame_id",
            observation
                .get("frame_id")
                .cloned()
                .unwrap_or(Value::str("unknown")),
        );
        r.set("dimensions", dims);
        r.set("overall_status", Value::str("NOT_COMPUTABLE"));
        r.set("mismatches", Value::Array(vec![mm]));
        r.set("correction_packet", corr);
        return r;
    }
    let frame = expected
        .get("frames")
        .and_then(|v| v.as_array())
        .and_then(|frames| {
            frames.iter().find(|f| f.get("frame_id") == observation.get("frame_id"))
        })
        .cloned()
        .unwrap_or_else(|| expected.clone());
    let observed = observation.get("observed").cloned().unwrap_or_else(Value::object);
    let mut dimensions = Value::object();
    let mut mismatches = Vec::new();
    let mut preserve = Vec::new();
    let mut change = Vec::new();
    let (gs, missing) = set_score(frame.get("geometry"), observed.get("geometry"));
    let mut g = Value::object();
    g.set("score", Value::Float(gs));
    g.set("status", Value::str(status_of(gs)));
    g.set(
        "evidence",
        Value::Array(missing.iter().map(|s| Value::str(s)).collect()),
    );
    dimensions.set("geometry", g);
    let fields = [
        ("state", "node_states"),
        ("ownership", "motif_ownership"),
        ("object", "object_states"),
        ("light", "light_states"),
        ("material", "material_states"),
    ];
    for (dim, field) in fields {
        let (score, items) = map_score(frame.get(field), observed.get(field));
        let mut d = Value::object();
        d.set("score", Value::Float(score));
        d.set("status", Value::str(status_of(score)));
        d.set(
            "evidence",
            Value::Array(
                items
                    .iter()
                    .map(|(k, e, o)| {
                        Value::str(format!(
                            "('{}', {}, {})",
                            k,
                            py_repr(e),
                            py_repr(o)
                        ))
                    })
                    .collect(),
            ),
        );
        dimensions.set(dim, d);
        for (key, exp, obs) in items {
            let mut mm = Value::object();
            mm.set("dimension", Value::str(dim));
            mm.set("code", Value::str(format!("{}_MISMATCH", field.to_ascii_uppercase())));
            let mut e = Value::object();
            e.set(&key, exp.clone());
            let mut o = Value::object();
            o.set(&key, obs);
            mm.set("expected", e);
            mm.set("observed", o);
            mm.set("severity", Value::str("high"));
            mismatches.push(mm);
            let label = field_label(field);
            change.push(Value::str(format!("set {} {} to {}", label, key, exp.py_str())));
        }
    }
    for (dim, field) in [("residue", "residue"), ("convergence", "convergence_sites")] {
        let (score, items) = set_score(frame.get(field), observed.get(field));
        let mut d = Value::object();
        d.set("score", Value::Float(score));
        d.set("status", Value::str(status_of(score)));
        d.set(
            "evidence",
            Value::Array(items.iter().map(|s| Value::str(s)).collect()),
        );
        dimensions.set(dim, d);
        for item in items {
            let mut mm = Value::object();
            mm.set("dimension", Value::str(dim));
            mm.set("code", Value::str(format!("MISSING_{}", dim.to_ascii_uppercase())));
            mm.set("expected", Value::str(&item));
            mm.set("observed", Value::Null);
            mm.set("severity", Value::str("high"));
            mismatches.push(mm);
            change.push(Value::str(format!("restore {}: {}", dim, item)));
        }
    }
    let cont = ["state", "ownership", "object", "residue", "convergence"]
        .iter()
        .map(|d| {
            dimensions
                .get(d)
                .and_then(|x| x.get("score"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
        })
        .fold(1.0, f64::min);
    let mut c = Value::object();
    c.set("score", Value::Float(cont));
    c.set("status", Value::str(status_of(cont)));
    c.set("evidence", Value::array());
    dimensions.set("continuity", c);
    for item in missing {
        let mut mm = Value::object();
        mm.set("dimension", Value::str("geometry"));
        mm.set("code", Value::str("MISSING_GEOMETRY"));
        mm.set("expected", Value::str(&item));
        mm.set("observed", Value::Null);
        mm.set("severity", Value::str("medium"));
        mismatches.push(mm);
        change.push(Value::str(format!("restore geometry: {}", item)));
    }
    if let Some(items) = dimensions.as_object() {
        for (dim, data) in items {
            if data.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0) >= 0.9 {
                preserve.push(Value::str(format!("preserve {} fidelity", dim)));
            }
        }
    }
    let mut prohibit = vec![
        Value::str("no unexplained state reset"),
        Value::str("no lost residue"),
        Value::str("no ownership change unless declared"),
        Value::str("no named esoterica in audience prompt"),
    ];
    prohibit.sort_by(|a, b| a.py_str().cmp(&b.py_str()));
    let avg = dimensions
        .as_object()
        .map(|items| {
            let sum: f64 = items
                .iter()
                .map(|(_, v)| v.get("score").and_then(|s| s.as_f64()).unwrap_or(0.0))
                .sum();
            ((sum / items.len() as f64) * 10000.0).round() / 10000.0
        })
        .unwrap_or(0.0);
    let overall = if avg >= 0.9
        && !mismatches.iter().any(|m| {
            matches!(
                m.get("severity").and_then(|v| v.as_str()),
                Some("high" | "critical")
            )
        }) {
        "PASS"
    } else {
        "REVISE"
    };
    let mut payload = Value::object();
    payload.set("expected", expected.clone());
    payload.set("observation", observation.clone());
    let report_id = sha256::sha256_hex(json::dumps_canonical(&payload).as_bytes());
    preserve.sort_by(|a, b| a.py_str().cmp(&b.py_str()));
    preserve.dedup_by(|a, b| a.py_str() == b.py_str());
    change.sort_by(|a, b| a.py_str().cmp(&b.py_str()));
    change.dedup_by(|a, b| a.py_str() == b.py_str());
    let mut corr = Value::object();
    corr.set("preserve", Value::Array(preserve));
    corr.set("change", Value::Array(change));
    corr.set("prohibit", Value::Array(prohibit));
    let mut r = Value::object();
    r.set("schema_version", Value::str("1.0.0"));
    r.set("report_id", Value::str(&report_id[..16]));
    r.set(
        "source_graph_id",
        expected.get("graph_id").cloned().unwrap_or(Value::Null),
    );
    r.set(
        "frame_id",
        observation.get("frame_id").cloned().unwrap_or(Value::Null),
    );
    r.set("dimensions", dimensions);
    r.set("overall_status", Value::str(overall));
    r.set("mismatches", Value::Array(mismatches));
    r.set("correction_packet", corr);
    r
}

fn field_label(field: &str) -> String {
    if field == "motif_ownership" {
        return "motif ownership".into();
    }
    if let Some(stem) = field.strip_suffix("_states") {
        return format!("{} state", stem.replace('_', " "));
    }
    field.replace('_', " ")
}

fn build_correction(report: &Value) -> Value {
    let correction = report
        .get("correction_packet")
        .cloned()
        .unwrap_or_else(Value::object);
    let mut result = Value::object();
    result.set("schema_version", Value::str("1.0.0"));
    result.set(
        "source_graph_id",
        report.get("source_graph_id").cloned().unwrap_or(Value::Null),
    );
    result.set(
        "frame_id",
        report.get("frame_id").cloned().unwrap_or(Value::Null),
    );
    result.set(
        "preserve",
        correction.get("preserve").cloned().unwrap_or_else(Value::array),
    );
    result.set(
        "change",
        correction.get("change").cloned().unwrap_or_else(Value::array),
    );
    result.set(
        "prohibit",
        correction.get("prohibit").cloned().unwrap_or_else(Value::array),
    );
    result.set("provider", Value::str("generic"));
    result.set("source_adapter_id", Value::Null);
    result.set(
        "instruction",
        Value::str("Regenerate the same frame identity. Preserve all listed invariants; change only listed mismatches; obey all prohibitions."),
    );
    let mut validation = Value::object();
    validation.set("status", Value::str("VALID"));
    validation.set("errors", Value::array());
    result.set("validation", validation);
    result
}

fn govern(previous: &str, current_path: &str, iteration: i64) -> Value {
    let current = load_mapping(current_path).unwrap_or_else(|_| Value::object());
    let previous = load_mapping(previous).unwrap_or_else(|_| Value::object());
    let mut payload = Value::object();
    payload.set("schema_version", Value::str("1.0.0"));
    payload.set(
        "source_graph_id",
        current
            .get("source_graph_id")
            .cloned()
            .unwrap_or(Value::str("unknown")),
    );
    payload.set(
        "frame_id",
        current
            .get("frame_id")
            .cloned()
            .unwrap_or(Value::str("unknown")),
    );
    payload.set(
        "previous_report_id",
        previous.get("report_id").cloned().unwrap_or(Value::Null),
    );
    payload.set(
        "current_report_id",
        current
            .get("report_id")
            .cloned()
            .unwrap_or(Value::str("unknown")),
    );
    payload.set("iteration", Value::Int(iteration));
    payload.set("max_iterations", Value::Int(3));
    payload.set("improved", Value::array());
    payload.set("regressed", Value::array());
    payload.set("unchanged_failures", Value::array());
    payload.set("decision", Value::str("CONTINUE"));
    payload.set("reason_vector", Value::array());
    let id = sha256::sha256_hex(json::dumps_canonical(&payload).as_bytes());
    payload.set("iteration_id", Value::str(&id[..16]));
    payload
}

fn differential_scores(report: &Value) -> Value {
    let dims = report.get("dimensions").cloned().unwrap_or_else(Value::object);
    let mut separate = Value::object();
    for name in ["geometry", "state", "residue", "convergence"] {
        let entry = dims.get(name).cloned().unwrap_or_else(Value::object);
        let mut row = Value::object();
        row.set("score", entry.get("score").cloned().unwrap_or(Value::Null));
        row.set("status", entry.get("status").cloned().unwrap_or(Value::Null));
        row.set(
            "evidence",
            entry.get("evidence").cloned().unwrap_or_else(Value::array),
        );
        separate.set(&format!("{}_fidelity", name), row);
    }
    let mut others = Value::object();
    if let Some(items) = dims.as_object() {
        for (k, v) in items {
            if !["geometry", "state", "residue", "convergence"].contains(&k.as_str()) && v.is_object()
            {
                let mut row = Value::object();
                row.set("score", v.get("score").cloned().unwrap_or(Value::Null));
                row.set("status", v.get("status").cloned().unwrap_or(Value::Null));
                others.set(k, row);
            }
        }
    }
    separate.set("other_dimensions", others);
    separate.set("aggregate_does_not_hide_critical", Value::Bool(true));
    separate
}

fn argparse_width() -> usize {
    let cols = terminal_columns().unwrap_or(80);
    cols.saturating_sub(2).max(1)
}

fn terminal_columns() -> Option<usize> {
    if let Ok(raw) = std::env::var("COLUMNS") {
        if let Ok(cols) = raw.parse::<usize>() {
            if cols > 0 {
                return Some(cols);
            }
        }
    }
    if unsafe { libc_isatty(1) } == 0 {
        return None;
    }
    let mut size = Winsize {
        row: 0,
        col: 0,
        x: 0,
        y: 0,
    };
    let rc = unsafe { libc_ioctl(1, 0x5413, &mut size) };
    if rc == 0 && size.col > 0 {
        Some(size.col as usize)
    } else {
        None
    }
}

#[repr(C)]
struct Winsize {
    row: u16,
    col: u16,
    x: u16,
    y: u16,
}

extern "C" {
    #[link_name = "isatty"]
    fn libc_isatty(fd: i32) -> i32;
    #[link_name = "ioctl"]
    fn libc_ioctl(fd: i32, req: u64, size: *mut Winsize) -> i32;
}

fn wrap_usage(parts: &[&str], width: usize) -> String {
    let prog = "closed_loop_visual_qa.py";
    let prefix = "usage: ";
    let usage = format!("{} {}", prog, parts.join(" "));
    if prefix.len() + usage.len() <= width {
        return format!("{}{}\n\n", prefix, usage);
    }
    let indent = " ".repeat(prefix.len() + prog.len() + 1);
    let mut lines: Vec<String> = Vec::new();
    let mut line: Vec<&str> = Vec::new();
    let mut line_len = prefix.len() as i32 - 1;
    let mut all: Vec<&str> = vec![prog];
    all.extend_from_slice(parts);
    for part in all {
        if line_len + 1 + part.len() as i32 > width as i32 && !line.is_empty() {
            lines.push(format!("{}{}", indent, line.join(" ")));
            line.clear();
            line_len = indent.len() as i32 - 1;
        }
        line.push(part);
        line_len += part.len() as i32 + 1;
    }
    if !line.is_empty() {
        lines.push(format!("{}{}", indent, line.join(" ")));
    }
    if let Some(first) = lines.first_mut() {
        *first = first[indent.len()..].to_string();
    }
    format!("{}{}\n\n", prefix, lines.join("\n"))
}

fn closed_loop_help() -> String {
    let parts = [
        "[-h]",
        "--expected",
        "EXPECTED",
        "--observation-input",
        "OBSERVATION_INPUT",
        "--source-graph-id",
        "SOURCE_GRAPH_ID",
        "--frame-id",
        "FRAME_ID",
        "[--observer OBSERVER]",
        "[--method {manual,generic-json,grok-vision}]",
        "[--confidence CONFIDENCE]",
        "[--previous-report PREVIOUS_REPORT]",
        "[--iteration ITERATION]",
        "--out",
        "OUT",
    ];
    let grouped = [
        "[-h]",
        "--expected EXPECTED",
        "--observation-input OBSERVATION_INPUT",
        "--source-graph-id SOURCE_GRAPH_ID",
        "--frame-id FRAME_ID",
        "[--observer OBSERVER]",
        "[--method {manual,generic-json,grok-vision}]",
        "[--confidence CONFIDENCE]",
        "[--previous-report PREVIOUS_REPORT]",
        "[--iteration ITERATION]",
        "--out OUT",
    ];
    let usage_parts: &[&str] = if kubrick_ports::argparse_fmt::python_keeps_option_with_metavar() {
        &grouped
    } else {
        &parts
    };
    let mut out = wrap_usage(usage_parts, argparse_width());
    out.push_str(
        "options:\n  -h, --help            show this help message and exit\n  --expected EXPECTED   storyboard state or expected frame YAML/JSON\n  --observation-input OBSERVATION_INPUT\n                        raw or structured observation\n  --source-graph-id SOURCE_GRAPH_ID\n  --frame-id FRAME_ID\n  --observer OBSERVER\n  --method {manual,generic-json,grok-vision}\n  --confidence CONFIDENCE\n  --previous-report PREVIOUS_REPORT\n                        prior fidelity report for iteration governance\n  --iteration ITERATION\n  --out OUT\n",
    );
    out
}
