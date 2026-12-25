include!("../common.rs");
include!("../path_safety.rs");

fn path_flags() -> &'static [&'static str] {
    &[
        "--adapter-packet","--answers","--artifact","--artifact-root","--board-judge-answers","--bundle",
        "--cache","--predictions","--previous-review","--compile-receipt","--current","--design","--expected",
        "--expected-state","--fidelity-report","--fit-verdicts","--final","--forge-bundle","--forge-export",
        "--graph","--grok-packet","--input","--script","--jev-verdicts","--ledger","--observation",
        "--observation-input","--out","--output","--packet","--plan","--previous","--previous-report",
        "--project","--receipt","--receipt-output","--report","--retrieval-receipt","--root","--run-ledger",
        "--schema","--source","--storyboard","--storyboard-plan","--takes","--write-ledger","--write_ledger",
    ]
}

fn write_path_flags() -> &'static [&'static str] {
    &["--artifact-root", "--cache", "--out", "--output", "--receipt-output", "--write-ledger", "--write_ledger"]
}

fn inline_prose(value: &str) -> bool {
    if value.contains('\n') || value.contains('\0') {
        return true;
    }
    if value.trim().starts_with("dramatic_problem") {
        return true;
    }
    value.len() > 512
}

fn looks_like_path(value: &str, root: &Path) -> bool {
    let candidate = root.join(expand_user(value));
    if candidate.exists() {
        return true;
    }
    if value.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    if value.contains('/') || value.contains('\\') || value.starts_with('.') || value.starts_with('~') {
        return true;
    }
    let suffix = Path::new(value).extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    matches!(suffix.as_str(), "fountain"|"jpeg"|"jpg"|"json"|"markdown"|"md"|"mov"|"mp4"|"png"|"txt"|"webp"|"yaml"|"yml")
}

fn is_path(flag: &str, value: &str, root: &Path) -> bool {
    if value.is_empty() || value == "-" || value.contains('\n') || value.contains('\0') {
        return false;
    }
    if path_flags().contains(&flag) {
        return true;
    }
    if flag != "--brief" && flag != "--evidence" {
        return false;
    }
    if inline_prose(value) {
        return false;
    }
    expand_user(value).is_absolute() || looks_like_path(value, root)
}

fn path_value(flag: &str, value: &str, root: &Path, project: Option<&Path>) -> Result<String, String> {
    if !is_path(flag, value, root) {
        return Ok(value.to_string());
    }
    let expanded = expand_user(value);
    let absolute = if expanded.is_absolute() { expanded } else { root.join(expanded) };
    if let Some(project) = project {
        let resolved = resolve_bounded_path(
            &absolute.display().to_string(),
            write_path_flags().contains(&flag),
            Some(project),
            true,
            None,
        )?;
        return Ok(resolved.display().to_string());
    }
    if expand_user(value).is_absolute() {
        Ok(value.to_string())
    } else {
        Ok(abs_resolve(&absolute).display().to_string())
    }
}

fn rewrite(argv: &[String], cwd: &str, project: Option<&Path>) -> Result<Vec<String>, String> {
    let root = {
        let text = if cwd.trim().is_empty() {
            env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).display().to_string()
        } else {
            cwd.trim().to_string()
        };
        abs_resolve(&expand_user(&text))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        let token = &argv[i];
        if token == "--" {
            out.extend(argv[i..].iter().cloned());
            break;
        }
        let (name, inline) = match token.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (token.as_str(), None),
        };
        let tracked = path_flags().contains(&name) || name == "--brief" || name == "--evidence";
        if tracked {
            if let Some(value) = inline {
                out.push(format!("{name}={}", path_value(name, value, &root, project)?));
                i += 1;
                continue;
            }
            if i + 1 < argv.len() && !argv[i + 1].starts_with("--") {
                out.push(token.clone());
                out.push(path_value(name, &argv[i + 1], &root, project)?);
                i += 2;
                continue;
            }
        }
        out.push(token.clone());
        i += 1;
    }
    Ok(out)
}

fn project_path_value(flag: &str, value: &str, root: &Path, force_path: bool) -> Result<String, String> {
    if !force_path && !path_flags().contains(&flag) && flag != "--brief" && flag != "--evidence" {
        return Ok(value.to_string());
    }
    if force_path {
        let resolved = resolve_bounded_path(value, write_path_flags().contains(&flag), Some(root), true, None)?;
        return Ok(resolved.display().to_string());
    }
    path_value(flag, value, root, Some(root))
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_else(|| "rewrite".into());
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    if call == "project_path_value" {
        let root = PathBuf::from(payload.get_str("root"));
        let force = matches!(payload.get("force_path"), Some(Value::Bool(true)));
        match project_path_value(&payload.get_str("flag"), &payload.get_str("value"), &root, force) {
            Ok(value) => println!("{value}"),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
        return;
    }
    let cwd = payload.get_str("cwd");
    let mut argv = Vec::new();
    if let Some(Value::List(items)) = payload.get("argv") {
        for item in items {
            if let Value::Str(s) = item {
                argv.push(s.clone());
            }
        }
    }
    let project_s = payload.get_str("project");
    let project = if project_s.is_empty() { None } else { Some(PathBuf::from(project_s)) };
    match rewrite(&argv, &cwd, project.as_deref()) {
        Ok(rewritten) => println!("{}", dumps_indent2(&Value::List(rewritten.into_iter().map(Value::Str).collect()))),
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}
