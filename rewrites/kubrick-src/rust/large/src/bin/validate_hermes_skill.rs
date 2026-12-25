use kcommon::paths::find_skill_root;
use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

fn parse_frontmatter(text: &str) -> Result<Vec<(String, String)>, String> {
    if !text.starts_with("---\n") {
        return Err("SKILL.md must begin with YAML frontmatter".into());
    }
    let end = text[4..].find("\n---\n").map(|i| i + 4);
    let Some(end) = end else {
        return Err("SKILL.md frontmatter is not closed".into());
    };
    let mut fields = Vec::new();
    for line in text[4..end].split('\n') {
        if line.is_empty() || line.starts_with(' ') || line.starts_with('\t') || !line.contains(':') {
            continue;
        }
        let (k, v) = line.split_once(':').unwrap();
        fields.push((k.trim().to_string(), v.trim().trim_matches('"').to_string()));
    }
    Ok(fields)
}

fn field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn referenced_relative_paths(text: &str) -> BTreeSet<String> {
    let re = Regex::new(r"`((?:references|schemas|scripts|evals|docs)/[^`\n]+)`").unwrap();
    let mut out = BTreeSet::new();
    for cap in re.captures_iter(text) {
        let value = cap.get(1).unwrap().as_str();
        if !value.contains(' ') && !value.starts_with('/') {
            out.insert(value.trim_end_matches(['.', ',', ';', ':']).to_string());
        }
    }
    out
}

fn validate_python(path: &Path, skill_root: &Path) -> Vec<String> {
    let output = Command::new("python3")
        .args([
            "-c",
            "import ast,sys; ast.parse(open(sys.argv[1], encoding='utf-8').read(), filename=sys.argv[1])",
            &path.to_string_lossy(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    match output {
        Ok(o) if o.status.success() => Vec::new(),
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            let msg = err
                .lines()
                .rev()
                .find(|l| l.contains("Error") || l.contains("error"))
                .unwrap_or(err.trim());
            let rel = path.strip_prefix(skill_root).unwrap_or(path);
            vec![format!("Python compile failure: {}: {}", rel.display(), msg.trim_start_matches("SyntaxError: ").trim_start_matches("UnicodeDecodeError: "))]
        }
        Err(e) => {
            let rel = path.strip_prefix(skill_root).unwrap_or(path);
            vec![format!("Python compile failure: {}: {}", rel.display(), e)]
        }
    }
}

fn python_syntax_error(path: &Path, skill_root: &Path) -> Vec<String> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            let rel = path.strip_prefix(skill_root).unwrap_or(path);
            return vec![format!("Python compile failure: {}: {}", rel.display(), e)];
        }
    };
    let output = Command::new("python3")
        .arg("-c")
        .arg("import ast,sys\ntry:\n ast.parse(sys.stdin.read(), filename=sys.argv[1])\nexcept Exception as exc:\n print(type(exc).__name__ + ':' + str(exc), end='')\n raise SystemExit(1)")
        .arg(path.to_string_lossy().as_ref())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = output else {
        return validate_python(path, skill_root);
    };
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(text.as_bytes());
    }
    let Ok(out) = child.wait_with_output() else {
        return validate_python(path, skill_root);
    };
    if out.status.success() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let msg = if let Some((_, rest)) = raw.split_once(':') {
        rest.to_string()
    } else {
        raw.to_string()
    };
    let rel = path.strip_prefix(skill_root).unwrap_or(path);
    vec![format!("Python compile failure: {}: {}", rel.display(), msg)]
}

fn main() {
    let skill_root = find_skill_root();
    let skill_file = skill_root.join("SKILL.md");
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    if !skill_file.is_file() {
        eprintln!("FAIL: SKILL.md missing");
        std::process::exit(1);
    }
    let skill_text = fs::read_to_string(&skill_file).unwrap_or_default();
    let mut fields = Vec::new();
    match parse_frontmatter(&skill_text) {
        Ok(f) => fields = f,
        Err(e) => errors.push(e),
    }
    let required = ["name", "description", "version", "author", "license", "platforms"];
    let mut missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|k| field(&fields, k).is_none())
        .collect();
    missing.sort();
    if !missing.is_empty() {
        errors.push(format!("Missing frontmatter fields: {}", missing.join(", ")));
    }
    if field(&fields, "name") != Some("kubrick") {
        errors.push("Frontmatter name must be 'kubrick'".into());
    }
    let description = field(&fields, "description").unwrap_or("").trim().to_string();
    let expected_description = "Builds continuity-safe cinematic stories and visuals.";
    if description != expected_description {
        errors.push(format!(
            "Frontmatter description must remain '{}' (got '{}')",
            expected_description, description
        ));
    }
    if description.chars().count() > 60 {
        errors.push(format!(
            "Frontmatter description exceeds 60 characters ({})",
            description.chars().count()
        ));
    }
    if !description.is_empty() && !description.ends_with('.') {
        errors.push("Frontmatter description must end with a period".into());
    }
    let marketing = ["powerful", "comprehensive", "seamless", "advanced"];
    if marketing.iter().any(|w| description.to_lowercase().contains(w)) {
        errors.push("Frontmatter description contains a marketing word".into());
    }
    let expected_version = fs::read_to_string(skill_root.join("VERSION"))
        .unwrap_or_default()
        .trim()
        .to_string();
    if field(&fields, "version") != Some(expected_version.as_str()) {
        errors.push(format!(
            "Frontmatter version must match VERSION (expected '{}', got '{}')",
            expected_version,
            field(&fields, "version").unwrap_or("None")
        ));
    }
    let author = field(&fields, "author").unwrap_or("").trim().to_string();
    let expected_author = "Daniel Meyer (scrimshawlife-ctrl), Hermes Agent";
    let forbidden = ["hermes", "nous", "nousresearch", "unknown", "todo"];
    if author.is_empty() {
        errors.push("Frontmatter author must be set to the skill author".into());
    } else if forbidden.iter().any(|f| author.to_lowercase() == *f) {
        errors.push(format!(
            "Frontmatter author must identify the real contributor (got '{}'; use '{}')",
            author, expected_author
        ));
    } else if author != expected_author {
        errors.push(format!(
            "Frontmatter author must be '{}' (got '{}')",
            expected_author, author
        ));
    }
    if field(&fields, "license").unwrap_or("").trim() != "MIT" {
        errors.push("Frontmatter license must match the root LICENSE policy".into());
    }
    if field(&fields, "platforms") != Some("[linux, macos, windows]") {
        errors.push("Frontmatter platforms must be [linux, macos, windows]".into());
    }
    let fm_block = skill_text.split("\n---\n").next().unwrap_or("");
    if !fm_block.contains("related_skills: []") {
        errors.push("metadata.hermes.related_skills must be an empty list".into());
    }
    let tags_re = Regex::new(r"(?m)^  hermes:\n    tags:").unwrap();
    if !tags_re.is_match(fm_block) {
        errors.push("metadata.hermes.tags must be present".into());
    }
    if fm_block.contains("blueprint:") {
        errors.push("Do not declare metadata.hermes.blueprint".into());
    }
    if fm_block.contains("required_environment_variables:") {
        errors.push("Do not invent required_environment_variables".into());
    }
    let headings = [
        "# Kubrick Skill",
        "## When to Use",
        "## Prerequisites",
        "## How to Run",
        "## Quick Reference",
        "## Procedure",
        "## Pitfalls",
        "## Verification",
    ];
    let mut positions = Vec::new();
    for h in headings {
        match skill_text.find(h) {
            Some(i) => positions.push(i),
            None => errors.push(format!("SKILL.md missing required heading: {}", h)),
        }
    }
    if positions.len() == headings.len() {
        let mut sorted = positions.clone();
        sorted.sort();
        if positions != sorted {
            errors.push("SKILL.md body headings are out of v0.21 contract order".into());
        }
    }
    if !skill_text.contains("When to Use") && !skill_text.contains("When to use") {
        errors.push("SKILL.md must include a When to Use section for skill selection".into());
    }
    if !skill_text.contains("When Not to Use") && !skill_text.contains("When not to use") {
        warnings.push("SKILL.md should include a When Not to Use section for negative activation tests".into());
    }
    if !skill_text.contains("${HERMES_SKILL_DIR}") {
        errors.push("SKILL.md must reference ${HERMES_SKILL_DIR} for installed-path script invocations".into());
    }
    if !skill_text.contains("`terminal`") {
        errors.push("SKILL.md must frame CLI invocations through the Hermes terminal tool".into());
    }
    if !skill_text.contains("[[as_document]]") {
        errors.push("SKILL.md must instruct [[as_document]] for frame and storyboard images".into());
    }
    let required_paths = [
        "SKILL.md",
        "kubrick.manifest.yaml",
        "QUICKSTART.md",
        "LICENSE",
        "references/hermes-runtime-contract.md",
        "references/corpus-index.yaml",
        "references/patterns",
        "schemas/motif-structure-graph.schema.yaml",
        "scripts/retrieve_symbolic_patterns.py",
        "scripts/manifest_contract.py",
        "scripts/diagnostics.py",
        "scripts/io_safety.py",
        "scripts/provenance.py",
        "scripts/runtime_identity.py",
        "scripts/validate_manifest.py",
        "scripts/test_receipt_identity.py",
        "scripts/test_diagnostics.py",
        "scripts/test_adapter_preservation.py",
        "scripts/test_installer.py",
        "scripts/build_motif_graph.py",
        "evals",
    ];
    for rel in required_paths {
        if !skill_root.join(rel).exists() {
            errors.push(format!("Required path missing: {}", rel));
        }
    }
    for rel in referenced_relative_paths(&skill_text) {
        if !skill_root.join(&rel).exists() {
            warnings.push(format!("Referenced path not resolved literally: {}", rel));
        }
    }
    let forbidden_re = [
        Regex::new(r"pip install -e").unwrap(),
        Regex::new(r"/Users/").unwrap(),
        Regex::new(r"[A-Za-z]:\\\\Users\\\\").unwrap(),
        Regex::new(r"(?i)continuity-forge installed and in PATH").unwrap(),
    ];
    let patterns = [
        "pip install -e",
        "/Users/",
        r"[A-Za-z]:\\\\Users\\\\",
        "continuity-forge installed and in PATH",
    ];
    for (re, pat) in forbidden_re.iter().zip(patterns.iter()) {
        if re.is_match(&skill_text) {
            errors.push(format!("Repository-only assumption found in SKILL.md: {}", pat));
        }
    }
    let mut scripts: Vec<_> = fs::read_dir(skill_root.join("scripts"))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("py"))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    scripts.sort();
    for path in &scripts {
        errors.extend(python_syntax_error(path, &skill_root));
    }
    let runtime_text = fs::read_to_string(skill_root.join("references/hermes-runtime-contract.md")).unwrap_or_default();
    if !runtime_text.contains("Continuity Forge") || !runtime_text.to_lowercase().contains("optional") {
        errors.push("Runtime contract must explicitly keep Continuity Forge optional".into());
    }
    if !skill_text.contains("NOT_COMPUTABLE") {
        errors.push("SKILL.md must retain fail-closed NOT_COMPUTABLE behavior".into());
    }
    if !skill_text.contains("standalone Hermes skill") {
        errors.push("SKILL.md must explicitly identify Kubrick as a standalone Hermes skill".into());
    }
    println!("Kubrick Hermes Skill Validation");
    println!("skill_root: {}", skill_root.display());
    println!("version: {}", field(&fields, "version").unwrap_or("UNKNOWN"));
    println!("python_scripts_checked: {}", scripts.len());
    for w in &warnings {
        println!("WARN: {}", w);
    }
    for e in &errors {
        eprintln!("FAIL: {}", e);
    }
    if !errors.is_empty() {
        eprintln!("status: FAIL ({} errors, {} warnings)", errors.len(), warnings.len());
        std::process::exit(1);
    }
    println!("status: PASS ({} warnings)", warnings.len());
}
