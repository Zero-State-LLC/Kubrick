include!("../common.rs");

fn run_module(module: &str, args: &[String], mypy_path: bool) -> Result<String, (i32, String)> {
    let mut cmd = std::process::Command::new("python3");
    cmd.arg("-m").arg(module).args(args).current_dir(skill_root());
    if mypy_path {
        cmd.env("MYPYPATH", skill_root().join("src"));
    }
    let output = cmd.output().unwrap_or_else(|_| std::process::exit(1));
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let combined = format!("{stdout}{stderr}");
    let code = output.status.code().unwrap_or(1);
    if code != 0 && combined.contains(&format!("No module named {module}")) {
        return Err((3, format!("{module} is not installed")));
    }
    if code != 0 && code != 1 {
        let trimmed = combined.trim();
        let shown: String = trimmed.chars().take(500).collect();
        return Err((2, format!("{module} exited {code}: {shown}")));
    }
    Ok(stdout)
}

fn relative_key(filename: &str) -> String {
    let path = PathBuf::from(filename);
    let resolved = path.canonicalize().unwrap_or(path);
    resolved.strip_prefix(skill_root()).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_else(|_| filename.replace('\\', "/"))
}

fn ruff_counts(raw: &str) -> Vec<(String, i64)> {
    let data = if raw.trim().is_empty() { Value::List(vec![]) } else { parse_json(raw).unwrap_or(Value::List(vec![])) };
    let mut counts: Vec<(String, i64)> = Vec::new();
    if let Value::List(items) = data {
        for item in items {
            if let Some(name) = item.get("filename").and_then(|v| v.as_str()) {
                let key = relative_key(name);
                if let Some(slot) = counts.iter_mut().find(|(k, _)| k == &key) {
                    slot.1 += 1;
                } else {
                    counts.push((key, 1));
                }
            }
        }
    }
    counts.sort_by(|a, b| a.0.cmp(&b.0));
    counts
}

fn mypy_counts(text: &str) -> Vec<(String, i64)> {
    let mut counts: Vec<(String, i64)> = Vec::new();
    for line in text.lines() {
        let line = line.trim().replace('\\', "/");
        let Some((path, rest)) = line.split_once(':') else { continue };
        if !(path.starts_with("scripts/") || path.starts_with("src/kubrick")) || !path.ends_with(".py") {
            continue;
        }
        let rest = rest.trim_start();
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 {
            continue;
        }
        let after = &rest[digits..];
        let after = if let Some(stripped) = after.strip_prefix(':') {
            let n = stripped.chars().take_while(|c| c.is_ascii_digit()).count();
            if n == 0 { after } else { &stripped[n..] }
        } else {
            after
        };
        if !after.starts_with(": error:") {
            continue;
        }
        if let Some(slot) = counts.iter_mut().find(|(k, _)| k == path) {
            slot.1 += 1;
        } else {
            counts.push((path.to_string(), 1));
        }
    }
    counts.sort_by(|a, b| a.0.cmp(&b.0));
    counts
}

fn collect_ruff() -> Result<Vec<(String, i64)>, (i32, String)> {
    let out = run_module("ruff", &["check".into(), "scripts".into(), "src/kubrick".into(), "--output-format".into(), "json".into(), "--exit-zero".into()], false)?;
    Ok(ruff_counts(&out))
}

fn py_files(dir: &Path, recursive: bool, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    fn walk(dir: &Path, recursive: bool, prefix: &str, found: &mut Vec<String>) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() && recursive {
                    walk(&path, true, prefix, found);
                } else if path.extension().and_then(|s| s.to_str()) == Some("py") {
                    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if prefix.is_empty() || name.starts_with(prefix) {
                        if let Ok(rel) = path.strip_prefix(skill_root()) {
                            found.push(rel.to_string_lossy().replace('\\', "/"));
                        }
                    }
                }
            }
        }
    }
    walk(dir, recursive, prefix, &mut found);
    found.sort();
    found
}

fn collect_mypy() -> Result<Vec<(String, i64)>, (i32, String)> {
    let common = ["--follow-imports=skip", "--ignore-missing-imports", "--no-error-summary", "--hide-error-context"];
    let mut src_args: Vec<String> = common.iter().map(|s| s.to_string()).collect();
    src_args.push("--explicit-package-bases".into());
    src_args.extend(py_files(&skill_root().join("src/kubrick"), true, ""));
    let src_out = run_module("mypy", &src_args, true)?;
    let tests = py_files(&skill_root().join("scripts"), false, "test_");
    let test_out = if tests.is_empty() {
        String::new()
    } else {
        let mut args: Vec<String> = common.iter().map(|s| s.to_string()).collect();
        args.extend(tests);
        run_module("mypy", &args, false)?
    };
    let mut merged = mypy_counts(&src_out);
    for (name, count) in mypy_counts(&test_out) {
        if let Some(slot) = merged.iter_mut().find(|(k, _)| k == &name) {
            slot.1 += count;
        } else {
            merged.push((name, count));
        }
    }
    merged.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(merged)
}

fn load_section(data: &Value, tool: &str) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    if let Some(Value::Map(items)) = data.get(tool) {
        for (k, v) in items {
            if let Value::Int(n) = v {
                out.push((k.clone(), *n));
            }
        }
    }
    out
}

fn count_of(rows: &[(String, i64)], name: &str) -> i64 {
    rows.iter().find(|(k, _)| k == name).map(|(_, n)| *n).unwrap_or(0)
}

fn print_help() {
    println!("usage: check_lint_ratchet.py [-h] [--update]");
    println!();
    println!("Per-file lint ratchet: ruff/mypy counts may only go down.");
    println!();
    println!("options:");
    println!("  -h, --help  show this help message and exit");
    println!("  --update    rewrite the baseline");
}

fn main() {
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        print_help();
        return;
    }
    let ruff = match collect_ruff() {
        Ok(v) => v,
        Err((code, msg)) => {
            eprintln!("lint ratchet: {msg}");
            std::process::exit(code);
        }
    };
    let mypy = match collect_mypy() {
        Ok(v) => v,
        Err((code, msg)) => {
            eprintln!("lint ratchet: {msg}");
            std::process::exit(code);
        }
    };
    let baseline_path = skill_root().join("scripts/lint_baseline.json");
    if flag_present(&args, "--update") {
        let mut ruff_map = Vec::new();
        for (k, n) in &ruff {
            if *n > 0 {
                ruff_map.push((k.clone(), Value::Int(*n)));
            }
        }
        let mut mypy_map = Vec::new();
        for (k, n) in &mypy {
            if *n > 0 {
                mypy_map.push((k.clone(), Value::Int(*n)));
            }
        }
        let payload = Value::Map(vec![
            ("schema_version".into(), Value::Str("1.0.0".into())),
            ("ruff".into(), Value::Map(ruff_map)),
            ("mypy".into(), Value::Map(mypy_map)),
        ]);
        let text = format!("{}\n", dumps_indent2(&payload));
        let _ = fs::write(&baseline_path, text);
        println!("lint ratchet: baseline written to scripts/lint_baseline.json");
        return;
    }
    if !baseline_path.is_file() {
        eprintln!("lint ratchet: baseline missing; run with --update");
        std::process::exit(2);
    }
    let data = parse_json(&fs::read_to_string(&baseline_path).unwrap_or_default()).unwrap_or(Value::Map(vec![]));
    let base_ruff = load_section(&data, "ruff");
    let base_mypy = load_section(&data, "mypy");
    let mut names_r: Vec<String> = base_ruff.iter().chain(ruff.iter()).map(|(k, _)| k.clone()).collect();
    names_r.sort();
    names_r.dedup();
    let mut names_m: Vec<String> = base_mypy.iter().chain(mypy.iter()).map(|(k, _)| k.clone()).collect();
    names_m.sort();
    names_m.dedup();
    let mut regressions = Vec::new();
    let mut tightenings = Vec::new();
    for name in names_r {
        let now = count_of(&ruff, &name);
        let was = count_of(&base_ruff, &name);
        if now > was {
            regressions.push(format!("RATCHET FAIL ruff {name}: {now} > {was}"));
        } else if now < was {
            tightenings.push(format!("RATCHET TIGHTEN ruff {name}: {now} < {was}"));
        }
    }
    for name in names_m {
        let now = count_of(&mypy, &name);
        let was = count_of(&base_mypy, &name);
        if now > was {
            regressions.push(format!("RATCHET FAIL mypy {name}: {now} > {was}"));
        } else if now < was {
            tightenings.push(format!("RATCHET TIGHTEN mypy {name}: {now} < {was}"));
        }
    }
    for line in &tightenings {
        println!("{line}");
    }
    if !regressions.is_empty() {
        for line in regressions {
            println!("{line}");
        }
        std::process::exit(1);
    }
    let tracked = base_ruff.len() + base_mypy.len();
    println!("lint ratchet: PASS ({tracked} files tracked)");
}
