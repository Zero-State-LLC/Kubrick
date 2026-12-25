include!("../common.rs");
include!("../path_safety.rs");
include!("../traceback.rs");
include!("../schema.rs");

fn jsonschema_present() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "import jsonschema"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn dumps_ascii(v: &Value) -> String {
    dumps_indent2_ascii(v, 0)
}

fn dumps_indent2_ascii(v: &Value, level: usize) -> String {
    match v {
        Value::Map(items) => {
            if items.is_empty() {
                return "{}".into();
            }
            let pad = "  ".repeat(level + 1);
            let close = "  ".repeat(level);
            let mut lines = Vec::new();
            for (k, val) in items {
                lines.push(format!("{pad}{}: {}", json_escape_ascii(k), dumps_indent2_ascii(val, level + 1)));
            }
            format!("{{\n{}\n{close}}}", lines.join(",\n"))
        }
        Value::List(items) => {
            if items.is_empty() {
                return "[]".into();
            }
            let pad = "  ".repeat(level + 1);
            let close = "  ".repeat(level);
            let lines: Vec<String> = items.iter().map(|item| format!("{pad}{}", dumps_indent2_ascii(item, level + 1))).collect();
            format!("[\n{}\n{close}]", lines.join(",\n"))
        }
        Value::Str(s) => json_escape_ascii(s),
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
    }
}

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
                let code = c as u32;
                if code > 0xFFFF {
                    let n = code - 0x10000;
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", 0xD800 + (n >> 10), 0xDC00 + (n & 0x3FF)));
                } else {
                    out.push_str(&format!("\\u{code:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn print_help() {
    println!("usage: validate_artifact.py [-h] --artifact ARTIFACT --schema SCHEMA");
    println!("                            [--output OUTPUT]");
    println!();
    println!("options:");
    println!("  -h, --help           show this help message and exit");
    println!("  --artifact ARTIFACT");
    println!("  --schema SCHEMA");
    println!("  --output OUTPUT");
}

fn emit_missing(path: &str, which: &str) -> ! {
    let root = skill_root();
    let script = root.join("scripts/validate_artifact.py");
    let module = root.join("src/kubrick/runtime/validate_artifact.py");
    let loader = root.join("src/kubrick/runtime/structured_io.py");
    let (run_module, run_code) = tb_runpy_lines();
    let script_line = tb_source_line(&script, 17);
    let module_line = tb_source_line(&module, 43);
    let main_line = tb_source_line(&module, 32);
    let load_line = tb_source_line(&loader, 15);
    let artifact_arg = if which == "artifact" { path } else { "/tmp/kubrick-present-artifact" };
    let schema_arg = if which == "schema" { path } else { "/tmp/kubrick-present-schema" };
    let probe = format!(
        "import traceback\nfrom pathlib import Path\nclass runpy:\n    @staticmethod\n    def run_module(*unused, **kw):\n        _mod()\ndef load(file_path):\n    {}\n    return file_path\na = type('A', (), {{'artifact': {artifact_arg:?}, 'schema': {schema_arg:?}}})()\ndef main():\n    {}\ndef _mod():\n    {}\ntry:\n    {}\nexcept Exception:\n    print(traceback.format_exc(), end='')\n",
        load_line.trim(),
        main_line.trim(),
        module_line.trim(),
        script_line.trim(),
    );
    // The probe needs the present file to exist so the failing call is the missing one.
    let _ = fs::write("/tmp/kubrick-present-artifact", "a: 1\n");
    let _ = fs::write("/tmp/kubrick-present-schema", "type: object\n");
    let probe_text = tb_probe(&probe);
    let run_mark = tb_underline_after(&probe_text, script_line.trim());
    let main_call_mark = tb_underline_after(&probe_text, module_line.trim());
    let load_mark = tb_underline_after(&probe_text, main_line.trim());
    let read_mark = tb_underline_after(&probe_text, load_line.trim());
    eprint!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    {}\n{}  File \"<frozen runpy>\", line {run_module}, in run_module\n  File \"<frozen runpy>\", line {run_code}, in _run_code\n  File \"{}\", line 43, in <module>\n    {}\n{}  File \"{}\", line 32, in main\n    {}\n{}  File \"{}\", line 15, in load_mapping\n    {}\n{}{}\n",
        script.display(),
        script_line.trim_start(),
        tb_with_mark(&run_mark),
        module.display(),
        module_line.trim_start(),
        tb_with_mark(&main_call_mark),
        module.display(),
        main_line.trim_start(),
        tb_with_mark(&load_mark),
        loader.display(),
        load_line.trim_start(),
        tb_with_mark(&read_mark),
        tb_pathlib_frames(path),
    );
    std::process::exit(1);
}

fn emit_not_mapping(path: &str, which: &str) -> ! {
    let root = skill_root();
    let script = root.join("scripts/validate_artifact.py");
    let module = root.join("src/kubrick/runtime/validate_artifact.py");
    let loader = root.join("src/kubrick/runtime/structured_io.py");
    let (run_module, run_code) = tb_runpy_lines();
    let script_line = tb_source_line(&script, 17);
    let module_line = tb_source_line(&module, 43);
    let main_line = tb_source_line(&module, 32);
    let raise_line = tb_source_line(&loader, 24);
    let artifact_arg = if which == "artifact" { path } else { "/tmp/kubrick-present-artifact" };
    let schema_arg = if which == "schema" { path } else { "/tmp/kubrick-present-schema" };
    let _ = fs::write("/tmp/kubrick-present-artifact", "a: 1\n");
    let _ = fs::write("/tmp/kubrick-present-schema", "type: object\n");
    let probe = format!(
        "import traceback\nfrom pathlib import Path\nclass runpy:\n    @staticmethod\n    def run_module(*unused, **kw):\n        _mod()\ndef load(path):\n    {}\na = type('A', (), {{'artifact': {artifact_arg:?}, 'schema': {schema_arg:?}}})()\ndef main():\n    {}\ndef _mod():\n    {}\ntry:\n    {}\nexcept Exception:\n    print(traceback.format_exc(), end='')\n",
        raise_line.trim(),
        main_line.trim(),
        module_line.trim(),
        script_line.trim(),
    );
    let probe_text = tb_probe(&probe);
    let run_mark = tb_underline_after(&probe_text, script_line.trim());
    let main_call_mark = tb_underline_after(&probe_text, module_line.trim());
    let load_mark = tb_underline_after(&probe_text, main_line.trim());
    eprint!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    {}\n{}  File \"<frozen runpy>\", line {run_module}, in run_module\n  File \"<frozen runpy>\", line {run_code}, in _run_code\n  File \"{}\", line 43, in <module>\n    {}\n{}  File \"{}\", line 32, in main\n    {}\n{}  File \"{}\", line 24, in load_mapping\n    {}\nValueError: {path} must contain a mapping\n",
        script.display(),
        script_line.trim_start(),
        tb_with_mark(&run_mark),
        module.display(),
        module_line.trim_start(),
        tb_with_mark(&main_call_mark),
        module.display(),
        main_line.trim_start(),
        tb_with_mark(&load_mark),
        loader.display(),
        raise_line.trim_start(),
    );
    std::process::exit(1);
}

fn main() {
    if !jsonschema_present() {
        eprintln!("jsonschema required. Install runtime dependencies: python3 -m pip install -r requirements.txt");
        std::process::exit(1);
    }
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        print_help();
        return;
    }
    let artifact = flag_value(&args, "--artifact");
    let schema = flag_value(&args, "--schema");
    if artifact.is_none() || schema.is_none() {
        eprintln!("usage: validate_artifact.py [-h] --artifact ARTIFACT --schema SCHEMA");
        eprintln!("                            [--output OUTPUT]");
        let mut missing = Vec::new();
        if artifact.is_none() { missing.push("--artifact"); }
        if schema.is_none() { missing.push("--schema"); }
        eprintln!("validate_artifact.py: error: the following arguments are required: {}", missing.join(", "));
        std::process::exit(2);
    }
    let artifact = artifact.unwrap();
    let schema = schema.unwrap();
    if !Path::new(&artifact).is_file() {
        emit_missing(&artifact, "artifact");
    }
    if !Path::new(&schema).is_file() {
        emit_missing(&schema, "schema");
    }
    let artifact_doc = load_mapping_file(&artifact).unwrap_or_else(|e| {
        if e.contains("must contain a mapping") {
            emit_not_mapping(&artifact, "artifact");
        }
        eprintln!("{e}");
        std::process::exit(1);
    });
    let schema_doc = load_mapping_file(&schema).unwrap_or_else(|e| {
        if e.contains("must contain a mapping") {
            emit_not_mapping(&schema, "schema");
        }
        eprintln!("{e}");
        std::process::exit(1);
    });
    let errors = iter_errors(&artifact_doc, &schema_doc, Path::new(&schema));
    let mut rows = Vec::new();
    for err in &errors {
        rows.push(Value::Map(vec![
            ("path".into(), Value::Str(render_path(&err.path))),
            ("message".into(), Value::Str(err.message.clone())),
            ("validator".into(), Value::Str(err.validator.clone())),
        ]));
    }
    let result = Value::Map(vec![
        ("status".into(), Value::Str(if errors.is_empty() { "VALID".into() } else { "INVALID".into() })),
        ("artifact".into(), Value::Str(artifact)),
        ("schema".into(), Value::Str(schema)),
        ("error_count".into(), Value::Int(errors.len() as i64)),
        ("errors".into(), Value::List(rows)),
    ]);
    let text = dumps_ascii(&result);
    if let Some(output) = flag_value(&args, "--output") {
        if let Err(err) = write_text_bounded(&output, &text, None) {
            eprintln!("error: {err}");
            std::process::exit(2);
        }
    }
    println!("{text}");
    if !errors.is_empty() {
        std::process::exit(1);
    }
}
