include!("../common.rs");

const VOLATILE: &[&str] = &["timestamp", "updated_at", "last_evolved", "cached_to", "logged_to"];

fn stable(value: &Value) -> Value {
    match value {
        Value::Map(items) => {
            let mut kept: Vec<(String, Value)> = items
                .iter()
                .filter(|(k, _)| !VOLATILE.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), stable(v)))
                .collect();
            kept.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Map(kept)
        }
        Value::List(items) => Value::List(items.iter().map(stable).collect()),
        other => other.clone(),
    }
}

fn digest(path: &Path) -> Result<String, String> {
    let loaded = load_mapping_file(&path.to_string_lossy())?;
    let payload = dumps_sorted_compact(&stable(&loaded));
    Ok(sha256_hex(payload.as_bytes()))
}

fn print_help() {
    println!("usage: check_repeatability.py [-h] [--output OUTPUT]");
    println!();
    println!("options:");
    println!("  -h, --help       show this help message and exit");
    println!("  --output OUTPUT");
}

fn usage_error(message: &str) -> ! {
    eprintln!("usage: check_repeatability.py [-h] [--output OUTPUT]");
    eprintln!("check_repeatability.py: error: {message}");
    std::process::exit(2);
}

fn main() {
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        print_help();
        return;
    }
    let mut output = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--output" {
            if i + 1 >= args.len() {
                usage_error("argument --output: expected one argument");
            }
            output = Some(args[i + 1].clone());
            i += 2;
            continue;
        }
        if let Some(rest) = args[i].strip_prefix("--output=") {
            output = Some(rest.to_string());
            i += 1;
            continue;
        }
        usage_error(&format!("unrecognized arguments: {}", args[i]));
    }
    let root = skill_root();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let temp = env::temp_dir().join(format!("kubrick-repeat-{stamp}"));
    let _ = fs::create_dir_all(&temp);
    let mut runs = Vec::new();
    for i in 1..=2 {
        let out = temp.join(format!("run-{i}"));
        let result = std::process::Command::new("python3")
            .arg(root.join("scripts/kubrick.py"))
            .args([
                "compile",
                "--brief",
                &root.join("examples/authority-transfer-storyboard/brief.yaml").to_string_lossy(),
                "--ledger",
                &root.join("examples/authority-transfer-storyboard/symbolic-ledger.yaml").to_string_lossy(),
                "--mode",
                "storyboard",
                "--storyboard-plan",
                &root.join("examples/authority-transfer-storyboard/storyboard-plan.yaml").to_string_lossy(),
                "--provider",
                "grok-imagine",
                "--out",
                &out.to_string_lossy(),
            ])
            .current_dir(&root)
            .output();
        let result = match result {
            Ok(result) => result,
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        };
        if !result.status.success() {
            eprint!(
                "{}\n{}\n",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            std::process::exit(1);
        }
        runs.push(out);
    }
    let artifacts = [
        "compile-receipt.json",
        "motif-graph.private.yaml",
        "structured-symbolic-packet.yaml",
        "storyboard-symbolic-state.yaml",
        "storyboard-transition-report.json",
        "model-adapter-packet.yaml",
        "grok-imagine-prompt-packet.yaml",
    ];
    let mut rows = Vec::new();
    let mut mismatches = Vec::new();
    for name in artifacts {
        let one = digest(&runs[0].join(name)).unwrap_or_else(|e| e);
        let two = digest(&runs[1].join(name)).unwrap_or_else(|e| e);
        if one != two {
            mismatches.push(Value::Str(name.into()));
        }
        rows.push((
            name.to_string(),
            Value::Map(vec![
                ("run_1".into(), Value::Str(one)),
                ("run_2".into(), Value::Str(two)),
            ]),
        ));
    }
    let status = if mismatches.is_empty() { "PASS" } else { "FAIL" };
    let report = Value::Map(vec![
        ("status".into(), Value::Str(status.into())),
        ("artifacts".into(), Value::Map(rows)),
        ("mismatches".into(), Value::List(mismatches)),
    ]);
    let text = dumps_indent2(&report);
    if let Some(path) = output {
        if let Some(parent) = Path::new(&path).parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, &text);
    }
    println!("{text}");
    let _ = fs::remove_dir_all(&temp);
    if status != "PASS" {
        std::process::exit(1);
    }
}
