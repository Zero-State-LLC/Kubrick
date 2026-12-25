include!("../common.rs");

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn mismatch(file: &str, expected: Value, observed: Value, reason: &str) -> Value {
    Value::Map(vec![
        ("file".into(), Value::Str(file.into())),
        ("expected".into(), expected),
        ("observed".into(), observed),
        ("reason".into(), Value::Str(reason.into())),
    ])
}

fn product_version(root: &Path) -> String {
    read(&root.join("VERSION")).trim().to_string()
}

fn manifest_version(path: &Path) -> Option<String> {
    let text = read(path);
    if text.is_empty() {
        return None;
    }
    let data = parse_json(&text).ok()?;
    data.get("version").and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn pyproject_version(text: &str) -> Option<String> {
    let rest = text.split_once("[project]")?.1;
    let section = rest.split('[').next().unwrap_or(rest);
    for line in section.lines() {
        let t = line.trim();
        if let Some(rhs) = t.strip_prefix("version") {
            let rhs = rhs.trim_start();
            if let Some(rhs) = rhs.strip_prefix('=') {
                let rhs = rhs.trim();
                if rhs.starts_with('"') {
                    if let Some(end) = rhs[1..].find('"') {
                        return Some(rhs[1..1 + end].to_string());
                    }
                }
            }
        }
    }
    None
}

fn skill_version(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("version:") {
            let token = rest.trim();
            if !token.is_empty() && !token.contains(char::is_whitespace) {
                return Some(token.to_string());
            }
        }
    }
    None
}

fn readme_version(text: &str) -> Option<String> {
    let mut start = 0;
    while let Some(idx) = text[start..].find("<em>") {
        let at = start + idx + 4;
        let rest = &text[at..];
        if rest.starts_with("0.") {
            let bytes = rest.as_bytes();
            let mut i = 2;
            let mut parts = 1;
            let mut digits = 0;
            while i < bytes.len() {
                if bytes[i].is_ascii_digit() {
                    digits += 1;
                    i += 1;
                    continue;
                }
                if bytes[i] == b'.' && digits > 0 && parts < 3 {
                    parts += 1;
                    digits = 0;
                    i += 1;
                    continue;
                }
                break;
            }
            if parts == 2 && digits > 0 {
                let next_ok = i == bytes.len() || !(bytes[i].is_ascii_digit() || bytes[i] == b'.');
                if next_ok {
                    return Some(rest[..i].to_string());
                }
            }
        }
        start = at;
    }
    None
}

fn changelog_version(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## [") {
            if let Some(end) = rest.find(']') {
                let ver = &rest[..end];
                if ver.starts_with("0.") && ver.matches('.').count() == 2 {
                    return Some(ver.to_string());
                }
            }
        }
    }
    None
}

fn engine_schema(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("SCHEMA_VERSION = \"") {
            if let Some(end) = rest.find('"') {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}

fn compiler_schema(text: &str) -> Option<String> {
    let key = "\"schema_version\": \"";
    let idx = text.find(key)?;
    let rest = &text[idx + key.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn opt(value: Option<String>) -> Value {
    match value {
        Some(v) => Value::Str(v),
        None => Value::Null,
    }
}

fn record(declarations: &mut Vec<(String, Value)>, mismatches: &mut Vec<Value>, file: &str, expected: &str, observed: Option<String>) {
    declarations.push((file.to_string(), opt(observed.clone())));
    if observed.as_deref() != Some(expected) {
        let reason = if observed.is_some() { "version mismatch" } else { "missing file" };
        mismatches.push(mismatch(file, Value::Str(expected.into()), opt(observed), reason));
    }
}

fn build_report(root: &Path) -> Value {
    let expected = product_version(root);
    let mut declarations = vec![("VERSION".into(), if expected.is_empty() { Value::Null } else { Value::Str(expected.clone()) })];
    let mut mismatches = Vec::new();
    if expected.is_empty() {
        mismatches.push(mismatch("VERSION", Value::Str("non-empty version".into()), Value::Null, "missing file"));
    }
    record(&mut declarations, &mut mismatches, "kubrick.manifest.yaml", &expected, manifest_version(&root.join("kubrick.manifest.yaml")));
    record(&mut declarations, &mut mismatches, "pyproject.toml", &expected, pyproject_version(&read(&root.join("pyproject.toml"))));
    record(&mut declarations, &mut mismatches, "SKILL.md", &expected, skill_version(&read(&root.join("SKILL.md"))));
    record(&mut declarations, &mut mismatches, "README.md", &expected, readme_version(&read(&root.join("README.md"))));
    record(&mut declarations, &mut mismatches, "CHANGELOG.md", &expected, changelog_version(&read(&root.join("CHANGELOG.md"))));

    let required = [
        ("README.md", vec!["docs/ROADMAP.md".to_string(), "CHANGELOG.md".to_string()]),
        ("SKILL.md", vec!["docs/ROADMAP.md".to_string(), "CHANGELOG.md".to_string()]),
        ("docs/RELEASE-CHECKLIST.md", vec![format!("v{expected}")]),
    ];
    let mut checks = Vec::new();
    for (relative, values) in required {
        let text = read(&root.join(relative));
        let mut row = Vec::new();
        for value in values {
            let present = text.contains(&value);
            if !present {
                mismatches.push(mismatch(relative, Value::Str(value.clone()), Value::Null, "missing current release reference"));
            }
            row.push((value, Value::Bool(present)));
        }
        checks.push((relative.to_string(), Value::Map(row)));
    }
    let roadmap = root.join("docs/ROADMAP.md").is_file();
    if !roadmap {
        mismatches.push(mismatch("docs/ROADMAP.md", Value::Str("file".into()), Value::Null, "missing current release reference"));
    }
    checks.push(("docs/ROADMAP.md".into(), Value::Map(vec![("file".into(), Value::Bool(roadmap))])));

    let hub = root.join("skills/kubrick");
    if hub.is_dir() {
        let observed = if hub.join("VERSION").is_file() { Some(read(&hub.join("VERSION")).trim().to_string()) } else { None };
        record(&mut declarations, &mut mismatches, "skills/kubrick/VERSION", &expected, observed);
        record(&mut declarations, &mut mismatches, "skills/kubrick/kubrick.manifest.yaml", &expected, manifest_version(&hub.join("kubrick.manifest.yaml")));
        record(&mut declarations, &mut mismatches, "skills/kubrick/pyproject.toml", &expected, pyproject_version(&read(&hub.join("pyproject.toml"))));
        record(&mut declarations, &mut mismatches, "skills/kubrick/SKILL.md", &expected, skill_version(&read(&hub.join("SKILL.md"))));
    }

    let engine = engine_schema(&read(&root.join("src/kubrick/plan/production_engine.py")));
    let compilers = compiler_schema(&read(&root.join("src/kubrick/surfaces/surface_common.py")));
    let envelopes = vec![
        ("src/kubrick/plan/production_engine.py".to_string(), opt(engine.clone())),
        ("src/kubrick/surfaces/surface_common.py".to_string(), opt(compilers.clone())),
    ];
    for (name, observed) in &envelopes {
        if observed.as_str() != Some("0.16.0") {
            mismatches.push(mismatch(
                name,
                Value::Str("0.16.0".into()),
                observed.clone(),
                "envelope schema id must stay 0.16.0 and does not track the product version",
            ));
        }
    }

    Value::Map(vec![
        ("status".into(), Value::Str(if mismatches.is_empty() { "READY".into() } else { "NOT_READY".into() })),
        ("expected_version".into(), Value::Str(expected)),
        ("declarations".into(), Value::Map(declarations)),
        ("reference_checks".into(), Value::Map(checks)),
        ("envelope_schema_versions".into(), Value::Map(envelopes)),
        ("non_tracking_schemas".into(), Value::Map(vec![
            ("production_envelope".into(), Value::Str("0.16.0".into())),
            ("installer_receipt".into(), Value::Str("1.0.0".into())),
        ])),
        ("mismatches".into(), Value::List(mismatches)),
        ("tag_allowed".into(), Value::Bool(false)),
    ])
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") {
        return;
    }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let root = {
        let given = payload.get_str("root");
        if given.is_empty() { skill_root() } else { PathBuf::from(given) }
    };
    let mut report = build_report(&root);
    if let Value::Map(items) = &mut report {
        let ready = items.iter().any(|(k, v)| k == "mismatches" && matches!(v, Value::List(list) if list.is_empty()));
        if let Some(slot) = items.iter_mut().find(|(k, _)| k == "tag_allowed") {
            slot.1 = Value::Bool(ready);
        }
    }
    println!("{}", dumps_indent2(&report));
}
