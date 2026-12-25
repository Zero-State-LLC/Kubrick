include!("../common.rs");
use std::collections::BTreeSet;

fn excluded_dir(name: &str) -> bool {
    matches!(name, "__pycache__" | ".venv" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".git" | ".github" | "out" | "dist" | "skills" | "usage")
}

fn excluded_file(name: &str) -> bool {
    matches!(name, "package_optional_skill.sh" | "sync_hub_skill.sh" | "PR_BODY.md" | "PR_BODY_HARDENING.md" | "PUSH_INSTRUCTIONS.md")
}

fn iter_files(base: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    if !base.exists() {
        return found;
    }
    if base.is_file() {
        if let Some(name) = base.file_name().and_then(|s| s.to_str()) {
            found.insert(name.to_string());
        }
        return found;
    }
    walk(base, base, &mut found);
    found
}

fn walk(root: &Path, dir: &Path, found: &mut BTreeSet<String>) {
    let entries = match fs::read_dir(dir) { Ok(v) => v, Err(_) => return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if excluded_dir(&name) { continue; }
            walk(root, &path, found);
        } else if path.is_file() {
            if excluded_file(&name) { continue; }
            if let Ok(rel) = path.strip_prefix(root) {
                found.insert(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    fs::read(a).ok() == fs::read(b).ok() && a.is_file() && b.is_file()
}

fn collect_mismatches(root: &Path) -> Vec<String> {
    let hub = root.join("skills/kubrick");
    let mut errors = Vec::new();
    if !hub.is_dir() {
        if !root.join(".git").exists() {
            return errors;
        }
        return vec!["skills/kubrick missing; run scripts/sync_hub_skill.sh".into()];
    }
    let compare = [
        "SKILL.md","VERSION","LICENSE","CHANGELOG.md","QUICKSTART.md","README.md",
        "kubrick.manifest.yaml","pyproject.toml","requirements.txt","install.sh",
        "scripts","src","schemas","references","examples","templates","evals","docs","assets",
    ];
    for relative in compare {
        let src = root.join(&relative);
        let dst = hub.join(&relative);
        if !src.exists() { continue; }
        if src.is_file() {
            if !dst.is_file() {
                errors.push(format!("hub missing file: {relative}"));
            } else if !same_bytes(&src, &dst) {
                errors.push(format!("hub drift: {relative}"));
            }
            continue;
        }
        let mut src_files = iter_files(&src);
        let mut dst_files = iter_files(&dst);
        src_files.retain(|f| !excluded_file(Path::new(f).file_name().and_then(|s| s.to_str()).unwrap_or("")));
        dst_files.retain(|f| !excluded_file(Path::new(f).file_name().and_then(|s| s.to_str()).unwrap_or("")));
        for item in src_files.difference(&dst_files) {
            errors.push(format!("hub missing: {relative}/{item}"));
        }
        for item in dst_files.difference(&src_files) {
            errors.push(format!("hub extra: {relative}/{item}"));
        }
        for item in src_files.intersection(&dst_files) {
            if !same_bytes(&src.join(item), &dst.join(item)) {
                errors.push(format!("hub drift: {relative}/{item}"));
            }
        }
    }
    errors
}

fn generator_mismatches(root: &Path) -> Vec<String> {
    let hub = root.join("skills/kubrick");
    if !hub.is_dir() {
        if !root.join(".git").exists() {
            return vec![];
        }
        return vec!["skills/kubrick missing; run scripts/sync_hub_skill.sh".into()];
    }
    let script = root.join("scripts/sync_hub_skill.sh");
    if !script.is_file() {
        return vec!["scripts/sync_hub_skill.sh is missing".into()];
    }
    let dest = std::env::temp_dir().join(format!("kubrick-hub-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dest);
    let status = std::process::Command::new("bash")
        .arg(&script)
        .current_dir(root)
        .env("KUBRICK_HUB_DEST", &dest)
        .output();
    match status {
        Ok(proc) if proc.status.success() => {}
        Ok(proc) => {
            let detail = String::from_utf8_lossy(if proc.stderr.is_empty() { &proc.stdout } else { &proc.stderr });
            let detail = detail.trim();
            let detail = if detail.len() > 240 { &detail[..240] } else { detail };
            let _ = fs::remove_dir_all(&dest);
            return vec![format!("hub generator failed: {detail}")];
        }
        Err(err) => return vec![format!("hub generator failed: {err}")],
    }
    let left = iter_files(&dest);
    let right = iter_files(&hub);
    let mut errors = Vec::new();
    for item in left.difference(&right) {
        errors.push(format!("generator missing from mirror: {item}"));
    }
    for item in right.difference(&left) {
        errors.push(format!("mirror file not produced by generator: {item}"));
    }
    for item in left.intersection(&right) {
        if !same_bytes(&dest.join(item), &hub.join(item)) {
            errors.push(format!("mirror is not the generator output: {item}"));
        }
    }
    let _ = fs::remove_dir_all(&dest);
    errors
}

fn main() {
    let root = skill_root();
    let mut errors = collect_mismatches(&root);
    errors.extend(generator_mismatches(&root));
    let args = args();
    if flag_present(&args, "--json") {
        let payload = Value::Map(vec![
            ("status".into(), Value::Str(if errors.is_empty() { "PASS".into() } else { "FAIL".into() })),
            ("error_count".into(), Value::Int(errors.len() as i64)),
            ("errors".into(), Value::List(errors.iter().take(200).cloned().map(Value::Str).collect())),
            ("hint".into(), Value::Str("run: bash scripts/sync_hub_skill.sh".into())),
        ]);
        println!("{}", dumps_indent2(&payload));
    } else if errors.is_empty() {
        println!("skills/kubrick hub sync: PASS");
    } else {
        eprintln!("skills/kubrick hub sync: FAIL");
        for err in errors.iter().take(50) {
            eprintln!("  - {err}");
        }
        if errors.len() > 50 {
            eprintln!("  … {} more", errors.len() - 50);
        }
        eprintln!("Fix: bash scripts/sync_hub_skill.sh");
    }
    std::process::exit(if errors.is_empty() { 0 } else { 1 });
}

