use kcommon::jsonutil::python_json_dumps;
use kcommon::schema::{render_path, validate};
use kcommon::yamlload::load_structured;
use std::env;
use std::path::PathBuf;
use std::process;

fn arg_option(args: &[String], name: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            return args.get(i + 1).cloned();
        }
        if let Some(rest) = args[i].strip_prefix(&format!("{}=", name)) {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("usage: validate_artifact.py [-h] --artifact ARTIFACT --schema SCHEMA\n                            [--output OUTPUT]\n\noptions:\n  -h, --help           show this help message and exit\n  --artifact ARTIFACT\n  --schema SCHEMA\n  --output OUTPUT\n");
        return;
    }
    let artifact = arg_option(&args, "--artifact").unwrap_or_else(|| {
        eprintln!("error: the following arguments are required: --artifact, --schema");
        process::exit(2);
    });
    let schema = arg_option(&args, "--schema").unwrap_or_else(|| {
        eprintln!("error: the following arguments are required: --schema");
        process::exit(2);
    });
    let output = arg_option(&args, "--output");
    let artifact_val = load_structured(&PathBuf::from(&artifact)).unwrap_or_else(|e| {
        eprintln!("{}", e);
        process::exit(1);
    });
    let schema_val = load_structured(&PathBuf::from(&schema)).unwrap_or_else(|e| {
        eprintln!("{}", e);
        process::exit(1);
    });
    let errors = validate(&artifact_val, &schema_val, PathBuf::from(&schema).as_path());
    let mut err_json = Vec::new();
    for e in &errors {
        err_json.push(serde_json::json!({
            "path": render_path(&e.path),
            "message": e.message,
            "validator": e.validator,
        }));
    }
    let result = serde_json::json!({
        "status": if errors.is_empty() { "VALID" } else { "INVALID" },
        "artifact": artifact,
        "schema": schema,
        "error_count": errors.len() as i64,
        "errors": err_json,
    });
    let text = python_json_dumps(&result, Some(2), false, true);
    if let Some(out) = output {
        let _ = kcommon::paths::write_text(PathBuf::from(out).as_path(), &text);
    }
    println!("{}", text);
    process::exit(if errors.is_empty() { 0 } else { 1 });
}
