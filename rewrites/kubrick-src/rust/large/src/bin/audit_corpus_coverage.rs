use kcommon::cli::arg_option;
use kcommon::jsonutil::python_json_dumps;
use kcommon::paths::{find_skill_root, write_text};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

const GRAMMAR: &[&str] = &[
    "calcination", "dissolution", "separation", "conjunction", "fermentation", "distillation",
    "coagulation", "sublimation", "putrefaction", "fixation", "circulation", "multiplication",
    "projection", "initiation", "contamination", "fragmentation", "descent",
];

fn slug(text: &str) -> String {
    let folded: String = text.nfkd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect();
    let lowered = folded.to_lowercase().replace('\'', "").replace('\u{2019}', "");
    let re = Regex::new(r"[^a-z0-9]+").unwrap();
    re.replace_all(&lowered, "_").trim_matches('_').to_string()
}

fn lexicon_slugs(text: &str) -> BTreeSet<String> {
    let heading = Regex::new(r"(?m)^##\s+(?:\d+\.\s+)?(.+?)\s*$").unwrap();
    let mut found = BTreeSet::new();
    for cap in heading.captures_iter(text) {
        let base = slug(cap.get(1).unwrap().as_str());
        if base.is_empty() {
            continue;
        }
        found.insert(base.clone());
        if let Some(rest) = base.strip_prefix("the_principle_of_") {
            found.insert(rest.to_string());
        } else if let Some(rest) = base.strip_prefix("the_") {
            found.insert(rest.to_string());
        }
        if let Some((left, _)) = base.split_once("_or_") {
            found.insert(left.to_string());
        }
        if base.contains("_et_") {
            found.insert(base.replace("_et_", "_"));
        }
    }
    found.remove("");
    found
}

fn parse_yaml_ids(path: &Path) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let Ok(text) = fs::read_to_string(path) else { return ids; };
    let id_line = Regex::new(r"^\s*-?\s*(?:id|pattern_id):\s*([a-z0-9_\-]+)\s*$").unwrap();
    let list_id = Regex::new(r"^\s*-\s+([a-z0-9_\-]+)\s*$").unwrap();
    for line in text.lines() {
        if let Some(c) = id_line.captures(line).or_else(|| list_id.captures(line)) {
            ids.insert(c.get(1).unwrap().as_str().to_string());
        }
    }
    ids
}

fn parse_manifest_paths(path: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    let Ok(text) = fs::read_to_string(path) else { return paths; };
    let re = Regex::new(r"^\s*path:\s*(\S+)\s*$").unwrap();
    for line in text.lines() {
        if let Some(c) = re.captures(line) {
            paths.push(c.get(1).unwrap().as_str().to_string());
        }
    }
    paths
}

fn route_counts(registry_text: &str) -> BTreeMap<String, i64> {
    let mut counts = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut in_routes = false;
    let route_key = Regex::new(r"^  ([a-z0-9_\-]+):\s*$").unwrap();
    let route_item = Regex::new(r"^  - \S+").unwrap();
    for line in registry_text.lines() {
        if line.trim() == "default_routes:" {
            in_routes = true;
            current = None;
            continue;
        }
        if !in_routes {
            continue;
        }
        if !line.is_empty() && !line.starts_with(' ') {
            break;
        }
        if let Some(c) = route_key.captures(line) {
            let name = c.get(1).unwrap().as_str().to_string();
            counts.entry(name.clone()).or_insert(0);
            current = Some(name);
            continue;
        }
        if current.is_some() && route_item.is_match(line) {
            if let Some(cur) = &current {
                *counts.get_mut(cur).unwrap() += 1;
            }
        }
    }
    counts
}

fn string_list(value: Option<&Value>) -> Option<Vec<String>> {
    let arr = value?.as_array()?;
    let mut items = Vec::new();
    for item in arr {
        let s = item.as_str()?;
        if s.trim().is_empty() {
            return None;
        }
        items.push(s.trim().to_string());
    }
    if items.len() != arr.len() {
        return None;
    }
    Some(items)
}

fn thin_fields(payload: &Map<String, Value>) -> Vec<String> {
    let mut missing = Vec::new();
    match payload.get("source_status").and_then(|v| v.as_str()) {
        Some(s) if !s.trim().is_empty() => {}
        _ => missing.push("source_status".into()),
    }
    for key in ["applicable_formats", "applicable_genres", "cultural_scope", "lexicon_links"] {
        if string_list(payload.get(key)).is_none() {
            missing.push(key.into());
        }
    }
    missing
}

fn walk_json(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return; };
    let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk_json(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("json") {
            out.push(path);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = find_skill_root();
    let patterns_dir = root.join("references/patterns");
    let manifests = root.join("references/pattern-manifests");
    let index = root.join("references/corpus-index.yaml");
    let registry = root.join("references/executable-corpus-registry.yaml");
    let lexicon = root.join("references/esoteric-alchemical-lexicon.md");
    let mut errors: Vec<String> = Vec::new();
    let mut patterns: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    let mut domains: BTreeMap<String, i64> = BTreeMap::new();
    let mut tiers: BTreeMap<String, i64> = BTreeMap::new();
    if !patterns_dir.is_dir() {
        errors.push(format!("pattern directory missing: {}", patterns_dir.display()));
    } else {
        let mut files = Vec::new();
        walk_json(&patterns_dir, &mut files);
        files.sort();
        for path in files {
            let relative = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            let text = match fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    errors.push(format!("invalid JSON: {}: {}", relative, e));
                    continue;
                }
            };
            let loaded: Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    errors.push(format!("invalid JSON: {}: {}", relative, e));
                    continue;
                }
            };
            let Some(obj) = loaded.as_object() else {
                errors.push(format!("pattern sidecar must be an object: {}", relative));
                continue;
            };
            let payload = obj.clone();
            let Some(pattern_id) = payload.get("pattern_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else {
                errors.push(format!("missing pattern_id: {}", relative));
                continue;
            };
            let pattern_id = pattern_id.to_string();
            if patterns.contains_key(&pattern_id) {
                errors.push(format!("duplicate pattern_id: {}", pattern_id));
            }
            if path.file_stem().and_then(|s| s.to_str()) != Some(pattern_id.as_str()) {
                errors.push(format!(
                    "filename/id mismatch: {} != {}",
                    path.file_stem().unwrap().to_string_lossy(),
                    pattern_id
                ));
            }
            let domain = payload.get("domain").and_then(|v| v.as_str());
            *domains.entry(domain.unwrap_or("UNKNOWN").to_string()).or_insert(0) += 1;
            let tier = payload.get("source_tier").and_then(|v| v.as_str());
            *tiers.entry(tier.unwrap_or("UNKNOWN").to_string()).or_insert(0) += 1;
            let directory = path.strip_prefix(&patterns_dir).ok().and_then(|p| p.iter().next()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if domain != Some(directory.as_str()) {
                errors.push(format!(
                    "directory/domain mismatch: {}: {} != {}",
                    pattern_id,
                    directory,
                    domain.unwrap_or("UNKNOWN")
                ));
            }
            let thin = thin_fields(&payload);
            if !thin.is_empty() {
                errors.push(format!("thin sidecar: {}: missing {}", pattern_id, thin.join(", ")));
            }
            if let Some(family) = payload.get("grammar_family") {
                if !family.is_null() {
                    let shown = family.as_str().map(|s| s.to_string()).unwrap_or_else(|| family.to_string());
                    if family.as_str().map(|s| GRAMMAR.contains(&s)).unwrap_or(false) == false {
                        errors.push(format!("invalid grammar_family: {}: {}", pattern_id, shown));
                    }
                }
            }
            patterns.insert(pattern_id, payload);
        }
    }
    let sidecar_ids: BTreeSet<String> = patterns.keys().cloned().collect();
    let mut manifest_ids = BTreeSet::new();
    let mut coverage = Map::new();
    if manifests.is_dir() {
        let mut files: Vec<_> = fs::read_dir(&manifests).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().and_then(|s| s.to_str()) == Some("yaml")).collect();
        files.sort();
        for manifest in files {
            let ids = parse_yaml_ids(&manifest);
            manifest_ids.extend(ids.iter().cloned());
            coverage.insert(manifest.file_name().unwrap().to_string_lossy().to_string(), json!(ids.len() as i64));
            for rel in parse_manifest_paths(&manifest) {
                if !root.join(&rel).is_file() {
                    errors.push(format!("manifest path missing: {}: {}", manifest.file_name().unwrap().to_string_lossy(), rel));
                }
            }
        }
    } else {
        errors.push("pattern manifest directory missing".into());
    }
    let registry_ids = parse_yaml_ids(&registry);
    let index_ids = parse_yaml_ids(&index);
    let pairs = [
        ("unmanifested sidecar", sidecar_ids.difference(&manifest_ids).cloned().collect::<Vec<_>>()),
        ("manifest id without sidecar", manifest_ids.difference(&sidecar_ids).cloned().collect::<Vec<_>>()),
        ("unregistered sidecar", sidecar_ids.difference(&registry_ids).cloned().collect::<Vec<_>>()),
        ("registry id without sidecar", registry_ids.difference(&sidecar_ids).cloned().collect::<Vec<_>>()),
        ("unindexed sidecar", sidecar_ids.difference(&index_ids).cloned().collect::<Vec<_>>()),
        ("index id without sidecar", index_ids.difference(&sidecar_ids).cloned().collect::<Vec<_>>()),
    ];
    for (label, mut found) in pairs {
        found.sort();
        for id in found {
            errors.push(format!("{}: {}", label, id));
        }
    }
    let slugs = if lexicon.is_file() {
        lexicon_slugs(&fs::read_to_string(&lexicon).unwrap_or_default())
    } else {
        errors.push("lexicon missing".into());
        BTreeSet::new()
    };
    let mut lexicon_counts: HashMap<String, i64> = HashMap::new();
    let mut lexicon_order: Vec<String> = Vec::new();
    for (pattern_id, payload) in &patterns {
        if let Some(links) = string_list(payload.get("lexicon_links")) {
            for link in links {
                if !lexicon_counts.contains_key(&link) {
                    lexicon_order.push(link.clone());
                }
                *lexicon_counts.entry(link.clone()).or_insert(0) += 1;
                if !slugs.contains(&link) {
                    errors.push(format!("dead lexicon link: {}: {}", pattern_id, link));
                }
            }
        }
    }
    let mut top: Vec<(String, i64)> = lexicon_order.into_iter().map(|k| {
        let n = lexicon_counts[&k];
        (k, n)
    }).collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    top.truncate(20);
    let top_json: Vec<Value> = top.into_iter().map(|(k, v)| json!([k, v])).collect();
    let registry_text = fs::read_to_string(&registry).unwrap_or_default();
    let report = json!({
        "status": if errors.is_empty() { "PASS" } else { "FAIL" },
        "total_sidecars": sidecar_ids.len() as i64,
        "manifested_sidecars": sidecar_ids.intersection(&manifest_ids).count() as i64,
        "registry_sidecars": sidecar_ids.intersection(&registry_ids).count() as i64,
        "indexed_sidecars": sidecar_ids.intersection(&index_ids).count() as i64,
        "domains": domains,
        "source_tiers": tiers,
        "route_counts": route_counts(&registry_text),
        "top_lexicon_links": top_json,
        "manifest_coverage": coverage,
        "unmanifested_sidecars": sidecar_ids.difference(&manifest_ids).cloned().collect::<Vec<_>>(),
        "manifest_ids_without_sidecars": manifest_ids.difference(&sidecar_ids).cloned().collect::<Vec<_>>(),
        "registry_ids_without_sidecars": registry_ids.difference(&sidecar_ids).cloned().collect::<Vec<_>>(),
        "sidecars_not_in_registry": sidecar_ids.difference(&registry_ids).cloned().collect::<Vec<_>>(),
        "sidecars_not_in_index": sidecar_ids.difference(&index_ids).cloned().collect::<Vec<_>>(),
        "index_references_without_sidecars": index_ids.difference(&sidecar_ids).cloned().collect::<Vec<_>>(),
        "errors": errors,
        "warnings": [],
    });
    // json! BTreeMap serializes sorted; Python dict(sorted()) also sorted. Good.
    // coverage used insertion order of sorted manifests. json Map preserve_order. Good.
    let text = python_json_dumps(&report, Some(2), false, true) + "\n";
    let dest = arg_option(&args, "--output").map(PathBuf::from).unwrap_or_else(|| root.join("out/kubrick/corpus-coverage.json"));
    if let Err(e) = write_text(&dest, &text) {
        eprintln!("error: {}", e);
        std::process::exit(2);
    }
    print!("{}", text);
    std::process::exit(if errors.is_empty() { 0 } else { 1 });
}
