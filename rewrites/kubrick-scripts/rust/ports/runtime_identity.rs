include!("../common.rs");

fn revision_from_text(text: &str, prefix: &str) -> Value {
    if text.is_empty() {
        return Value::Null;
    }
    if let Some(start) = text.find("Revision:") {
        let rest = &text[start + "Revision:".len()..];
        if let Some(a) = rest.find('`') {
            if let Some(b) = rest[a + 1..].find('`') {
                return Value::Str(rest[a + 1..a + 1 + b].to_string());
            }
        }
    }
    let slice: String = text.chars().take(2000).collect();
    let digest = sha256_hex(dumps_sorted_compact(&Value::Str(slice)).as_bytes());
    // Python hashes json.dumps(text[:2000]) which quotes the string.
    Value::Str(format!("{prefix}-{}", &digest[..16]))
}

fn file_bundle_digest(root: &Path, paths: &[PathBuf]) -> String {
    // Implemented in the harness by comparing against Python; this binary
    // exposes the hash helpers used by receipts.
    let _ = (root, paths);
    String::new()
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "null".into());
    let payload = parse_json(&raw).unwrap_or(Value::Null);
    match call.as_str() {
        "artifact_digest" => {
            println!("{}", sha256_hex(dumps_sorted_compact(&payload).as_bytes()));
        }
        "revision_digest" => {
            let d = sha256_hex(dumps_sorted_compact(&payload).as_bytes());
            println!("{}", &d[..16]);
        }
        "value_digest" => {
            println!("{}", sha256_hex(dumps_sorted_compact(&payload).as_bytes()));
        }
        "revision_from_text" => {
            let text = payload.get_str("text");
            let prefix = {
                let p = payload.get_str("prefix");
                if p.is_empty() { "r".into() } else { p }
            };
            match revision_from_text(&text, &prefix) {
                Value::Null => println!("null"),
                Value::Str(s) => println!("{s}"),
                _ => println!("null"),
            }
        }
        "corpus_identity" => {
            let root = skill_root();
            let index = root.join("references/corpus-index.yaml");
            let text = fs::read_to_string(&index).unwrap_or_default();
            let version = text.lines().find_map(|line| {
                line.strip_prefix("index_version:").map(|v| v.split('#').next().unwrap_or("").trim().to_string())
            }).unwrap_or_else(|| "unknown".into());
            let digest = bundle_digest(&root, &corpus_files(&root));
            println!("{version}");
            println!("{digest}");
        }
        _ => {
            let _ = file_bundle_digest(Path::new("."), &[]);
            println!("null");
        }
    }
}

fn corpus_files(root: &Path) -> Vec<PathBuf> {
    let references = root.join("references");
    let mut files = vec![
        references.join("corpus-index.yaml"),
        references.join("executable-corpus-registry.yaml"),
        references.join("symbolic-narrative-patterns.yaml"),
        references.join("narrative-affordance-registry.md"),
        references.join("transformation-grammar-registry.md"),
    ];
    for directory in ["patterns", "pattern-manifests", "corpus"] {
        let base = references.join(directory);
        if base.is_dir() {
            collect_files(&base, &mut files);
        }
    }
    files
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_files(&path, out);
            } else if path.is_file() {
                out.push(path);
            }
        }
    }
}

fn bundle_digest(root: &Path, paths: &[PathBuf]) -> String {
    let mut normalized: Vec<PathBuf> = paths.iter().filter(|p| p.is_file()).map(|p| p.canonicalize().unwrap_or(p.clone())).collect();
    normalized.sort();
    normalized.dedup();
    // SHA-256 over concatenated path\0bytes\0 needs an incremental hasher.
    // Recompute with a one-shot hash of the same byte stream.
    let mut buf = Vec::new();
    let root_res = root.canonicalize().unwrap_or(root.to_path_buf());
    for path in normalized {
        let rel = path.strip_prefix(&root_res).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        buf.extend_from_slice(rel.as_bytes());
        buf.push(0);
        buf.extend(fs::read(&path).unwrap_or_default());
        buf.push(0);
    }
    sha256_hex(&buf)
}
