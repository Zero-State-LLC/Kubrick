include!("../common.rs");

fn skill_root_fixed() -> PathBuf {
    // Match kubrick.paths.SKILL_ROOT: the tree that holds this checkout's scripts.
    let mut dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if dir.join("scripts/validate_hermes_skill.py").is_file() && dir.join("SKILL.md").is_file() {
            return dir;
        }
        if !dir.pop() {
            return skill_root();
        }
    }
}

fn parse_frontmatter(text: &str) -> Result<Vec<(String, String)>, String> {
    if !text.starts_with("---\n") {
        return Err("SKILL.md must begin with YAML frontmatter".into());
    }
    let Some(end) = text[4..].find("\n---\n").map(|i| i + 4) else {
        return Err("SKILL.md frontmatter is not closed".into());
    };
    let mut fields = Vec::new();
    for line in text[4..end].split('\n') {
        if line.is_empty() || line.starts_with(|c: char| c.is_whitespace()) || !line.contains(':') {
            continue;
        }
        let (key, value) = line.split_once(':').unwrap();
        let value = value.trim().trim_matches('"').to_string();
        fields.push((key.trim().to_string(), value));
    }
    Ok(fields)
}

fn field<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn referenced_relative_paths(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            if let Some(end) = text[i + 1..].find('`') {
                let value = &text[i + 1..i + 1 + end];
                let prefixes = ["references/", "schemas/", "scripts/", "evals/", "docs/"];
                if prefixes.iter().any(|p| value.starts_with(p))
                    && !value.contains(' ')
                    && !value.contains('\n')
                    && !value.starts_with('/')
                {
                    let trimmed = value.trim_end_matches(['.', ',', ';', ':']);
                    if !found.iter().any(|v| v == trimmed) {
                        found.push(trimmed.to_string());
                    }
                }
                i += end + 2;
                continue;
            }
        }
        i += 1;
    }
    found.sort();
    found
}

fn python_compile_error(path: &Path) -> Option<String> {
    let script = "import ast,sys\nfrom pathlib import Path\np=Path(sys.argv[1])\ntry:\n    ast.parse(p.read_text(encoding='utf-8'), filename=str(p))\nexcept (OSError, SyntaxError, UnicodeError) as exc:\n    print(exc)\n    raise SystemExit(1)\n";
    let output = std::process::Command::new("python3")
        .args(["-c", script, &path.to_string_lossy()])
        .output()
        .ok()?;
    if output.status.success() {
        None
    } else {
        Some(String::from_utf8_lossy(&output.stdout).trim_end().to_string())
    }
}

fn py_repr(value: Option<&str>) -> String {
    match value {
        None => "None".into(),
        Some(s) => {
            let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
            let mut out = String::new();
            out.push(quote);
            for ch in s.chars() {
                if ch == quote || ch == '\\' {
                    out.push('\\');
                }
                out.push(ch);
            }
            out.push(quote);
            out
        }
    }
}

fn main() {
    let root = skill_root_fixed();
    let skill = root.join("SKILL.md");
    if !skill.is_file() {
        eprintln!("FAIL: SKILL.md missing");
        std::process::exit(1);
    }
    let skill_text = fs::read_to_string(&skill).unwrap_or_default();
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let frontmatter = match parse_frontmatter(&skill_text) {
        Ok(fields) => fields,
        Err(exc) => {
            errors.push(exc);
            Vec::new()
        }
    };
    let required = ["author", "description", "license", "name", "platforms", "version"];
    let missing: Vec<&str> = required.iter().copied().filter(|key| field(&frontmatter, key).is_none()).collect();
    if !missing.is_empty() {
        errors.push(format!("Missing frontmatter fields: {}", missing.join(", ")));
    }
    if field(&frontmatter, "name") != Some("kubrick") {
        errors.push("Frontmatter name must be 'kubrick'".into());
    }
    let description = field(&frontmatter, "description").unwrap_or("").trim().to_string();
    let expected_description = "Builds continuity-safe cinematic stories and visuals.";
    if description != expected_description {
        errors.push(format!(
            "Frontmatter description must remain {} (got {})",
            py_repr(Some(expected_description)),
            py_repr(Some(&description))
        ));
    }
    if description.chars().count() > 60 {
        errors.push(format!("Frontmatter description exceeds 60 characters ({})", description.chars().count()));
    }
    if !description.is_empty() && !description.ends_with('.') {
        errors.push("Frontmatter description must end with a period".into());
    }
    let marketing = ["powerful", "comprehensive", "seamless", "advanced"];
    if marketing.iter().any(|word| description.to_lowercase().contains(word)) {
        errors.push("Frontmatter description contains a marketing word".into());
    }
    let expected_version = fs::read_to_string(root.join("VERSION")).unwrap_or_default().trim().to_string();
    if field(&frontmatter, "version") != Some(expected_version.as_str()) {
        errors.push(format!(
            "Frontmatter version must match VERSION (expected {}, got {})",
            py_repr(Some(&expected_version)),
            py_repr(field(&frontmatter, "version"))
        ));
    }
    let author = field(&frontmatter, "author").unwrap_or("").trim().to_string();
    let expected_author = "Daniel Meyer (scrimshawlife-ctrl), Hermes Agent";
    let forbidden = ["hermes", "nous", "nousresearch", "unknown", "todo"];
    if author.is_empty() {
        errors.push("Frontmatter author must be set to the skill author".into());
    } else if forbidden.contains(&author.to_lowercase().as_str()) {
        errors.push(format!(
            "Frontmatter author must identify the real contributor (got {}; use {})",
            py_repr(Some(&author)),
            py_repr(Some(expected_author))
        ));
    } else if author != expected_author {
        errors.push(format!(
            "Frontmatter author must be {} (got {})",
            py_repr(Some(expected_author)),
            py_repr(Some(&author))
        ));
    }
    if field(&frontmatter, "license").unwrap_or("").trim() != "MIT" {
        errors.push("Frontmatter license must match the root LICENSE policy".into());
    }
    if field(&frontmatter, "platforms") != Some("[linux, macos, windows]") {
        errors.push("Frontmatter platforms must be [linux, macos, windows]".into());
    }
    let fm_block = skill_text.split("\n---\n").next().unwrap_or("");
    if !fm_block.contains("related_skills: []") {
        errors.push("metadata.hermes.related_skills must be an empty list".into());
    }
    let has_tags = fm_block.lines().collect::<Vec<_>>().windows(2).any(|pair| pair[0] == "  hermes:" && pair[1].starts_with("    tags:"));
    if !has_tags {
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
    for heading in headings {
        match skill_text.find(heading) {
            Some(index) => positions.push(index),
            None => errors.push(format!("SKILL.md missing required heading: {heading}")),
        }
    }
    if positions.len() == headings.len() && positions.windows(2).any(|pair| pair[0] > pair[1]) {
        errors.push("SKILL.md body headings are out of v0.21 contract order".into());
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
    for relative in required_paths {
        if !root.join(relative).exists() {
            errors.push(format!("Required path missing: {relative}"));
        }
    }
    for relative in referenced_relative_paths(&skill_text) {
        if !root.join(&relative).exists() {
            warnings.push(format!("Referenced path not resolved literally: {relative}"));
        }
    }
    if skill_text.contains("pip install -e") {
        errors.push("Repository-only assumption found in SKILL.md: pip install -e".into());
    }
    if skill_text.contains("/Users/") {
        errors.push("Repository-only assumption found in SKILL.md: /Users/".into());
    }
    if skill_text.as_bytes().windows(8).any(|w| {
        w[0].is_ascii_alphabetic() && w[1] == b':' && w[2] == b'\\' && &w[3..] == b"Users\\"
    }) {
        errors.push("Repository-only assumption found in SKILL.md: [A-Za-z]:\\\\Users\\\\".into());
    }
    if skill_text.to_lowercase().contains("continuity-forge installed and in path") {
        errors.push("Repository-only assumption found in SKILL.md: continuity-forge installed and in PATH".into());
    }
    let mut scripts: Vec<PathBuf> = fs::read_dir(root.join("scripts"))
        .map(|entries| entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().and_then(|s| s.to_str()) == Some("py")).collect())
        .unwrap_or_default();
    scripts.sort();
    for path in &scripts {
        if let Some(exc) = python_compile_error(path) {
            let relative = path.strip_prefix(&root).unwrap_or(path);
            errors.push(format!("Python compile failure: {}: {exc}", relative.display()));
        }
    }
    let runtime = fs::read_to_string(root.join("references/hermes-runtime-contract.md")).unwrap_or_default();
    if !runtime.contains("Continuity Forge") || !runtime.to_lowercase().contains("optional") {
        errors.push("Runtime contract must explicitly keep Continuity Forge optional".into());
    }
    if !skill_text.contains("NOT_COMPUTABLE") {
        errors.push("SKILL.md must retain fail-closed NOT_COMPUTABLE behavior".into());
    }
    if !skill_text.contains("standalone Hermes skill") {
        errors.push("SKILL.md must explicitly identify Kubrick as a standalone Hermes skill".into());
    }
    println!("Kubrick Hermes Skill Validation");
    println!("skill_root: {}", root.display());
    println!("version: {}", field(&frontmatter, "version").unwrap_or("UNKNOWN"));
    println!("python_scripts_checked: {}", scripts.len());
    for warning in &warnings {
        println!("WARN: {warning}");
    }
    for error in &errors {
        eprintln!("FAIL: {error}");
    }
    if !errors.is_empty() {
        eprintln!("status: FAIL ({} errors, {} warnings)", errors.len(), warnings.len());
        std::process::exit(1);
    }
    println!("status: PASS ({} warnings)", warnings.len());
}
