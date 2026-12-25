include!("../common.rs");

fn project_root() -> PathBuf {
    let configured = env::var("KUBRICK_PROJECT_DIR").unwrap_or_default();
    if !configured.trim().is_empty() {
        return PathBuf::from(configured.trim()).canonicalize().unwrap_or_else(|_| PathBuf::from(configured.trim()));
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn artifact_root() -> PathBuf {
    if !env::var("KUBRICK_PROJECT_DIR").unwrap_or_default().trim().is_empty() {
        return project_root();
    }
    let caller = env::var("KUBRICK_CALLER_CWD").unwrap_or_default();
    if !caller.trim().is_empty() {
        return PathBuf::from(caller.trim()).canonicalize().unwrap_or_else(|_| PathBuf::from(caller.trim()));
    }
    project_root()
}

fn within(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}

fn unwritable(path: &Path, error: &str) -> ! {
    let msg = "Kubrick artifact location is not writable; refusing to continue";
    if matches!(env::var("KUBRICK_DIAGNOSTICS").unwrap_or_default().to_lowercase().as_str(), "json" | "1" | "true") {
        let payload = Value::Map(vec![
            ("schema_version".into(), Value::Str("1.0.0".into())),
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("code".into(), Value::Str("ARTIFACT_DIR_UNWRITABLE".into())),
            ("exit_code".into(), Value::Int(4)),
            ("message".into(), Value::Str(msg.into())),
            ("reason_vector".into(), Value::List(vec![Value::Str("ARTIFACT_DIR_UNWRITABLE".into())])),
            ("context".into(), Value::Map(vec![
                ("path".into(), Value::Str(path.display().to_string())),
                ("error".into(), Value::Str(error.into())),
            ])),
            ("recoverable".into(), Value::Bool(true)),
        ]);
        eprintln!("{}", dumps_sorted_compact(&payload));
    } else {
        eprintln!("{msg}");
    }
    std::process::exit(4);
}

fn kubrick_out_dir(parts: &[String]) -> PathBuf {
    let base = artifact_root().join("out").join("kubrick");
    let mut path = base.clone();
    for part in parts {
        path.push(part);
    }
    let resolved = path.canonicalize().unwrap_or(path.clone());
    let base_res = base.canonicalize().unwrap_or(base.clone());
    if !within(&resolved, &base_res) && path.exists() {
        unwritable(&resolved, "artifact path escapes out/kubrick");
    }
    // Resolve `..` before the directory exists.
    let mut cleaned = base.clone();
    for part in parts {
        if part == ".." {
            cleaned.pop();
        } else if part != "." {
            cleaned.push(part);
        }
    }
    if !cleaned.starts_with(&base) {
        unwritable(&cleaned, "artifact path escapes out/kubrick");
    }
    let skill = skill_root();
    if cleaned.starts_with(&skill) && !cleaned.starts_with(skill.join("out")) {
        unwritable(&cleaned, "artifact path lands inside a protected skill tree");
    }
    if let Err(err) = fs::create_dir_all(&cleaned) {
        unwritable(&cleaned, &err.to_string());
    }
    let probe = cleaned.join(".kubrick-probe-check");
    if let Err(err) = fs::write(&probe, b"") {
        unwritable(&cleaned, &err.to_string());
    }
    let _ = fs::remove_file(&probe);
    cleaned.canonicalize().unwrap_or(cleaned)
}

fn main() {
    let args = args();
    if args.len() == 1 { return; }
    let call = flag_value(&args, "--call").unwrap_or_default();
    if call == "kubrick_out_dir" {
        let parts: Vec<String> = args.iter().skip(2).filter(|a| *a != "--call" && *a != "kubrick_out_dir").cloned().collect();
        // args: --call kubrick_out_dir part...
        let mut parts = Vec::new();
        let mut take = false;
        for arg in args.iter().skip(1) {
            if arg == "--call" { continue; }
            if arg == "kubrick_out_dir" { take = true; continue; }
            if take { parts.push(arg.clone()); }
        }
        println!("{}", kubrick_out_dir(&parts).display());
        return;
    }
    if call == "write_json_artifact" {
        let dir = flag_value(&args, "--dir").unwrap_or_default();
        let name = flag_value(&args, "--name").unwrap_or_default();
        let payload = flag_value(&args, "--payload").unwrap_or_default();
        let directory = PathBuf::from(&dir);
        let path = directory.join(&name);
        if Path::new(&name).file_name().and_then(|s| s.to_str()) != Some(name.as_str()) || name.is_empty() || name == "." || name == ".." {
            unwritable(&path, "artifact name must be a bare file name");
        }
        if let Err(err) = write_text(&path.display().to_string(), &payload) {
            unwritable(&path, &err.to_string());
        }
        println!("{}", path.display());
    }
}
