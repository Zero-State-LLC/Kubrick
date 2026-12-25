// Path containment and structured intake matching kubrick.runtime.io_safety.

fn expand_user(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    if raw == "~" {
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home);
        }
    }
    PathBuf::from(raw)
}

fn resolve_existing_prefix(path: &Path) -> PathBuf {
    let mut current = path.to_path_buf();
    let mut missing = Vec::new();
    loop {
        if current.exists() {
            let mut resolved = current.canonicalize().unwrap_or(current);
            for part in missing.iter().rev() {
                resolved.push(part);
            }
            return resolved;
        }
        match current.file_name() {
            Some(name) => {
                missing.push(name.to_os_string());
                if !current.pop() {
                    break;
                }
            }
            None => break,
        }
    }
    path.to_path_buf()
}

fn abs_resolve(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(path)
    };
    resolve_existing_prefix(&absolute)
}

fn project_root_path() -> PathBuf {
    let configured = env::var("KUBRICK_PROJECT_DIR").unwrap_or_default();
    if !configured.trim().is_empty() {
        abs_resolve(&expand_user(configured.trim()))
    } else {
        abs_resolve(&env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }
}

fn is_relative_to(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}

fn protected_skill_write(path: &Path) -> bool {
    let skill = abs_resolve(&skill_root());
    if !is_relative_to(path, &skill) {
        return false;
    }
    let rel = path.strip_prefix(&skill).unwrap().to_string_lossy().replace('\\', "/");
    if rel == "out" || rel.starts_with("out/") {
        return false;
    }
    for prefix in ["references", "schemas", "scripts", "skills", "evals", ".git", ".github", "assets"] {
        if rel == prefix || rel.starts_with(&format!("{prefix}/")) {
            return true;
        }
    }
    matches!(
        rel.as_str(),
        "SKILL.md" | "kubrick.manifest.yaml" | "VERSION" | "LICENSE" | "pyproject.toml" | "install.sh" | "install.ps1"
    )
}

fn resolve_bounded_path(
    raw: &str,
    for_write: bool,
    root: Option<&Path>,
    allow_skill_read: bool,
    enforce_project: Option<bool>,
) -> Result<PathBuf, String> {
    if raw.trim().is_empty() {
        return Err("empty path".into());
    }
    if raw.contains('\0') {
        return Err("nul byte in path".into());
    }
    let pinned = root.is_some() || !env::var("KUBRICK_PROJECT_DIR").unwrap_or_default().trim().is_empty();
    let enforce = enforce_project.unwrap_or(pinned);
    let proj = abs_resolve(root.unwrap_or(&project_root_path()));
    let mut candidate = expand_user(raw);
    if !candidate.is_absolute() {
        let base = if pinned { proj.clone() } else { env::current_dir().unwrap_or_else(|_| PathBuf::from(".")) };
        candidate = abs_resolve(&base.join(candidate));
    } else {
        candidate = abs_resolve(&candidate);
    }
    let skill = abs_resolve(&skill_root());
    let in_project = is_relative_to(&candidate, &proj);
    let in_skill = is_relative_to(&candidate, &skill);
    if for_write {
        if protected_skill_write(&candidate) || is_relative_to(&candidate, &proj.join(".kubrick").join("host-install")) {
            return Err(format!("refusing write into protected skill path: {}", candidate.display()));
        }
        if enforce && !in_project && !(in_skill && is_relative_to(&candidate, &skill.join("out"))) {
            return Err(format!("write path escapes project root {}: {}", proj.display(), candidate.display()));
        }
        return Ok(candidate);
    }
    if in_project {
        return Ok(candidate);
    }
    if allow_skill_read && in_skill {
        return Ok(candidate);
    }
    if enforce {
        return Err(format!(
            "read path escapes allowed roots ({}, skill): {}",
            proj.display(),
            candidate.display()
        ));
    }
    Ok(candidate)
}

fn load_structured(path: &str, root: Option<&Path>) -> Result<Value, String> {
    let resolved = resolve_bounded_path(path, false, root, true, None)?;
    let meta = fs::metadata(&resolved).map_err(|_| {
        format!("[Errno 2] No such file or directory: '{}'", resolved.display())
    })?;
    if meta.len() > 2_000_000 {
        return Err(format!("intake exceeds max_bytes ({} > 2000000): {}", meta.len(), resolved.display()));
    }
    let text = fs::read_to_string(&resolved).map_err(|e| e.to_string())?;
    if text.len() > 2_000_000 {
        return Err(format!("intake exceeds max_bytes after decode: {}", resolved.display()));
    }
    let data = if resolved.extension().and_then(|s| s.to_str()).unwrap_or("").eq_ignore_ascii_case("json") {
        parse_json(&text)?
    } else {
        parse_yaml(&text)?
    };
    Ok(if data == Value::Null { Value::Map(vec![]) } else { data })
}

fn write_text_bounded(path: &str, text: &str, root: Option<&Path>) -> Result<PathBuf, String> {
    let resolved = resolve_bounded_path(path, true, root, true, None)?;
    if let Some(parent) = resolved.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&resolved, text).map_err(|e| e.to_string())?;
    Ok(resolved)
}

fn write_structured(path: &str, data: &Value, root: Option<&Path>) -> Result<PathBuf, String> {
    let resolved = resolve_bounded_path(path, true, root, true, None)?;
    if let Some(parent) = resolved.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = if resolved.extension().and_then(|s| s.to_str()).unwrap_or("").eq_ignore_ascii_case("json") {
        format!("{}\n", dumps_indent2(data))
    } else {
        yaml_safe_dump(data)
    };
    fs::write(&resolved, text).map_err(|e| e.to_string())?;
    Ok(resolved)
}
