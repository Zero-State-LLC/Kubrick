include!("../common.rs");
include!("../path_safety.rs");
include!("../vision_core.rs");

fn json_escape_ascii(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 || (c as u32) > 126 => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn dumps_ascii(v: &Value, level: usize) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => {
            if items.is_empty() { return "[]".into(); }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&dumps_ascii(item, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push(']');
            out
        }
        Value::Map(items) => {
            if items.is_empty() { return "{}".into(); }
            let mut out = String::from("{\n");
            for (i, (k, val)) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&json_escape_ascii(k));
                out.push_str(": ");
                out.push_str(&dumps_ascii(val, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push('}');
            out
        }
    }
}

fn help_text() -> &'static str {
    "usage: vision_observe.py [-h] --input INPUT [--case CASE] [--out OUT]\n\nScore a take-QC fixture. No detector and no spend.\n\noptions:\n  -h, --help     show this help message and exit\n  --input INPUT\n  --case CASE    case id when the file holds several\n  --out OUT\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("usage: vision_observe.py [-h] --input INPUT [--case CASE] [--out OUT]\n");
    eprintln!("vision_observe.py: error: {message}");
    std::process::exit(2);
}

fn load_mapping(path: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|_| format!("[Errno 2] No such file or directory: '{path}'"))?;
    let data = if path.to_lowercase().ends_with(".json") {
        parse_json(&text)?
    } else {
        parse_yaml(&text)?
    };
    if matches!(data, Value::Null) || matches!(&data, Value::Map(m) if m.is_empty()) || matches!(&data, Value::List(l) if l.is_empty()) {
        return Ok(Value::Map(vec![]));
    }
    if data.as_map().is_none() {
        return Err(format!("{path} must contain a mapping"));
    }
    Ok(data)
}

fn failed(report: &Value) -> bool {
    match report {
        Value::List(items) => items.iter().any(|item| item.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE")),
        other => other.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE"),
    }
}

fn main() {
    let argv = args();
    if flag_present(&argv, "-h") || flag_present(&argv, "--help") {
        print!("{}", help_text());
        return;
    }
    let mut input = None;
    let mut case = None;
    let mut out = None;
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--input" => {
                i += 1;
                if i >= argv.len() { usage_error("argument --input: expected one argument"); }
                input = Some(argv[i].clone());
            }
            "--case" => {
                i += 1;
                if i >= argv.len() { usage_error("argument --case: expected one argument"); }
                case = Some(argv[i].clone());
            }
            "--out" => {
                i += 1;
                if i >= argv.len() { usage_error("argument --out: expected one argument"); }
                out = Some(argv[i].clone());
            }
            other => {
                if input.is_none() {
                    usage_error("the following arguments are required: --input");
                }
                usage_error(&format!("unrecognized arguments: {other}"));
            }
        }
        i += 1;
    }
    let Some(input) = input else { usage_error("the following arguments are required: --input") };
    let document = match load_mapping(&input) {
        Ok(value) => value,
        Err(err) => {
            println!("{}", dumps_ascii(&closed_qc("", &err), 0));
            std::process::exit(2);
        }
    };
    let report = if let Some(case_id) = case {
        match case_of(&document, &case_id) {
            Some(found) => score_take(&found),
            None => {
                println!("{}", dumps_ascii(&closed_qc(&case_id, "case is not in the fixture"), 0));
                std::process::exit(2);
            }
        }
    } else if matches!(document.get("cases"), Some(Value::List(_))) {
        Value::List(frames_of_qc(document.get("cases")).iter().map(score_take).collect())
    } else {
        score_take(&document)
    };
    let text = dumps_ascii(&report, 0);
    if let Some(path) = out {
        if let Err(err) = write_text_bounded(&path, &format!("{text}\n"), None) {
            eprintln!("{err}");
            std::process::exit(2);
        }
    }
    println!("{text}");
    std::process::exit(if failed(&report) { 2 } else { 0 });
}
