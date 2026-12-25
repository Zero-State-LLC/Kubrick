include!("../common.rs");

fn fold(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            'ä' => out.push('a'),
            'è' | 'é' => out.push('e'),
            'ï' => out.push('i'),
            '\'' | '\u{2019}' => {}
            c => out.push(c),
        }
    }
    out
}

fn slug(text: &str) -> String {
    let folded = fold(text).to_lowercase();
    let mut out = String::new();
    let mut dash = false;
    for ch in folded.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('_');
            dash = true;
        }
    }
    out.trim_matches('_').to_string()
}

fn lexicon_slugs(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("## ") else { continue };
        let heading = rest.trim();
        let heading = heading.split_once(". ").and_then(|(n, rest)| {
            if n.chars().all(|c| c.is_ascii_digit()) { Some(rest) } else { None }
        }).unwrap_or(heading);
        let base = slug(heading);
        if base.is_empty() { continue; }
        let mut add = |s: String| { if !s.is_empty() && !found.contains(&s) { found.push(s); } };
        add(base.clone());
        if let Some(rest) = base.strip_prefix("the_principle_of_") { add(rest.to_string()); }
        else if let Some(rest) = base.strip_prefix("the_") { add(rest.to_string()); }
        if let Some((left, _)) = base.split_once("_or_") { add(left.to_string()); }
        if base.contains("_et_") { add(base.replace("_et_", "_")); }
    }
    found
}

fn yaml_ids(path: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    let Ok(text) = fs::read_to_string(path) else { return ids };
    for line in text.lines() {
        let t = line.trim_start();
        let body = t.strip_prefix("- ").unwrap_or(t);
        if let Some(id) = body.strip_prefix("id:").or_else(|| body.strip_prefix("pattern_id:")) {
            let id = id.trim();
            if !id.is_empty() && !ids.iter().any(|x| x == id) { ids.push(id.to_string()); }
        } else if t.starts_with("- ") {
            let id = t[2..].trim();
            if !id.is_empty() && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') && !ids.iter().any(|x| x == id) {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

fn manifest_paths(path: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    if let Ok(text) = fs::read_to_string(path) {
        for line in text.lines() {
            let t = line.trim_start();
            if let Some(rest) = t.strip_prefix("path:") {
                let p = rest.trim();
                if !p.is_empty() { paths.push(p.to_string()); }
            }
        }
    }
    paths
}

fn route_counts(text: &str) -> Vec<(String, i64)> {
    let mut counts: Vec<(String, i64)> = Vec::new();
    let mut current: Option<String> = None;
    let mut in_routes = false;
    for line in text.lines() {
        if line.trim() == "default_routes:" {
            in_routes = true;
            current = None;
            continue;
        }
        if !in_routes { continue; }
        if !line.is_empty() && !line.starts_with(' ') { break; }
        if line.starts_with("  ") && !line.starts_with("   ") && line.trim_end().ends_with(':') {
            let key = line.trim().trim_end_matches(':').to_string();
            current = Some(key.clone());
            if !counts.iter().any(|(k, _)| k == &key) { counts.push((key, 0)); }
            continue;
        }
        if let Some(key) = &current {
            if line.starts_with("  - ") {
                if let Some(slot) = counts.iter_mut().find(|(k, _)| k == key) { slot.1 += 1; }
            }
        }
    }
    counts.sort_by(|a, b| a.0.cmp(&b.0));
    counts
}

fn collect_json(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() { collect_json(&path, out); }
            else if path.extension().and_then(|s| s.to_str()) == Some("json") { out.push(path); }
        }
    }
}

fn string_list(value: Option<&Value>) -> Option<Vec<String>> {
    let Value::List(items) = value? else { return None };
    let mut out = Vec::new();
    for item in items {
        match item {
            Value::Str(s) if !s.trim().is_empty() => out.push(s.trim().to_string()),
            _ => return None,
        }
    }
    Some(out)
}

fn build_report(root: &Path) -> Value {
    let patterns_dir = root.join("references/patterns");
    let mut files = Vec::new();
    collect_json(&patterns_dir, &mut files);
    files.sort();
    let mut errors = Vec::new();
    let mut patterns: Vec<(String, Value)> = Vec::new();
    let mut domains: Vec<(String, i64)> = Vec::new();
    let mut tiers: Vec<(String, i64)> = Vec::new();
    let families = ["calcination","dissolution","separation","conjunction","fermentation","distillation","coagulation","sublimation","putrefaction","fixation","circulation","multiplication","projection","initiation","contamination","fragmentation","descent"];
    for path in &files {
        let relative = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
        let text = fs::read_to_string(path).unwrap_or_default();
        let loaded = match parse_json(&text) {
            Ok(v) => v,
            Err(err) => { errors.push(format!("invalid JSON: {relative}: {err}")); continue; }
        };
        if loaded.as_map().is_none() {
            errors.push(format!("pattern sidecar must be an object: {relative}"));
            continue;
        }
        let pattern_id = loaded.get_str("pattern_id");
        if pattern_id.is_empty() {
            errors.push(format!("missing pattern_id: {relative}"));
            continue;
        }
        if patterns.iter().any(|(id, _)| id == &pattern_id) {
            errors.push(format!("duplicate pattern_id: {pattern_id}"));
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem != pattern_id {
            errors.push(format!("filename/id mismatch: {stem} != {pattern_id}"));
        }
        let domain = loaded.get("domain").and_then(|v| v.as_str()).unwrap_or("UNKNOWN").to_string();
        if let Some(slot) = domains.iter_mut().find(|(k, _)| k == &domain) { slot.1 += 1; } else { domains.push((domain.clone(), 1)); }
        let tier = loaded.get("source_tier").and_then(|v| v.as_str()).unwrap_or("UNKNOWN").to_string();
        if let Some(slot) = tiers.iter_mut().find(|(k, _)| k == &tier) { slot.1 += 1; } else { tiers.push((tier, 1)); }
        let directory = path.strip_prefix(&patterns_dir).ok().and_then(|p| p.components().next()).map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
        if loaded.get("domain").and_then(|v| v.as_str()) != Some(directory.as_str()) {
            errors.push(format!("directory/domain mismatch: {pattern_id}: {directory} != {domain}"));
        }
        let mut thin = Vec::new();
        if loaded.get("source_status").and_then(|v| v.as_str()).map(|s| s.trim().is_empty()).unwrap_or(true) {
            thin.push("source_status");
        }
        for key in ["applicable_formats","applicable_genres","cultural_scope","lexicon_links"] {
            if string_list(loaded.get(key)).map(|v| v.is_empty()).unwrap_or(true) {
                thin.push(key);
            }
        }
        if !thin.is_empty() {
            errors.push(format!("thin sidecar: {pattern_id}: missing {}", thin.join(", ")));
        }
        if let Some(family) = loaded.get("grammar_family").and_then(|v| v.as_str()) {
            if !families.contains(&family) {
                errors.push(format!("invalid grammar_family: {pattern_id}: {family}"));
            }
        }
        patterns.push((pattern_id, loaded));
    }
    let manifests_dir = root.join("references/pattern-manifests");
    let mut manifest_ids = Vec::new();
    let mut coverage = Vec::new();
    if manifests_dir.is_dir() {
        let mut manifests: Vec<PathBuf> = fs::read_dir(&manifests_dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().and_then(|s| s.to_str()) == Some("yaml")).collect();
        manifests.sort();
        for manifest in manifests {
            let ids = yaml_ids(&manifest);
            coverage.push((manifest.file_name().unwrap().to_string_lossy().to_string(), Value::Int(ids.len() as i64)));
            for id in ids { if !manifest_ids.contains(&id) { manifest_ids.push(id); } }
            for rel in manifest_paths(&manifest) {
                if !root.join(&rel).is_file() {
                    errors.push(format!("manifest path missing: {}: {rel}", manifest.file_name().unwrap().to_string_lossy()));
                }
            }
        }
    } else {
        errors.push("pattern manifest directory missing".into());
    }
    let registry = root.join("references/executable-corpus-registry.yaml");
    let index = root.join("references/corpus-index.yaml");
    let registry_ids = yaml_ids(&registry);
    let index_ids = yaml_ids(&index);
    let sidecar_ids: Vec<String> = patterns.iter().map(|(id, _)| id.clone()).collect();
    let pairs = [
        ("unmanifested sidecar", sidecar_ids.iter().filter(|id| !manifest_ids.contains(id)).cloned().collect::<Vec<_>>()),
        ("manifest id without sidecar", manifest_ids.iter().filter(|id| !sidecar_ids.contains(id)).cloned().collect::<Vec<_>>()),
        ("unregistered sidecar", sidecar_ids.iter().filter(|id| !registry_ids.contains(id)).cloned().collect::<Vec<_>>()),
        ("registry id without sidecar", registry_ids.iter().filter(|id| !sidecar_ids.contains(id)).cloned().collect::<Vec<_>>()),
        ("unindexed sidecar", sidecar_ids.iter().filter(|id| !index_ids.contains(id)).cloned().collect::<Vec<_>>()),
        ("index id without sidecar", index_ids.iter().filter(|id| !sidecar_ids.contains(id)).cloned().collect::<Vec<_>>()),
    ];
    for (label, mut found) in pairs {
        found.sort();
        for id in found { errors.push(format!("{label}: {id}")); }
    }
    let lexicon = root.join("references/esoteric-alchemical-lexicon.md");
    let slugs = if lexicon.is_file() { lexicon_slugs(&fs::read_to_string(&lexicon).unwrap_or_default()) } else { errors.push("lexicon missing".into()); Vec::new() };
    let mut link_counts: Vec<(String, i64)> = Vec::new();
    let mut sorted_ids = sidecar_ids.clone();
    sorted_ids.sort();
    for id in &sorted_ids {
        let payload = &patterns.iter().find(|(k, _)| k == id).unwrap().1;
        if let Some(links) = string_list(payload.get("lexicon_links")) {
            for link in links {
                if let Some(slot) = link_counts.iter_mut().find(|(k, _)| k == &link) { slot.1 += 1; } else { link_counts.push((link.clone(), 1)); }
                if !slugs.contains(&link) {
                    errors.push(format!("dead lexicon link: {id}: {link}"));
                }
            }
        }
    }
    link_counts.sort_by(|a, b| b.1.cmp(&a.1));
    domains.sort_by(|a, b| a.0.cmp(&b.0));
    tiers.sort_by(|a, b| a.0.cmp(&b.0));
    let registry_text = fs::read_to_string(&registry).unwrap_or_default();
    let status = if errors.is_empty() { "PASS" } else { "FAIL" };
    Value::Map(vec![
        ("status".into(), Value::Str(status.into())),
        ("total_sidecars".into(), Value::Int(sidecar_ids.len() as i64)),
        ("manifested_sidecars".into(), Value::Int(sidecar_ids.iter().filter(|id| manifest_ids.contains(id)).count() as i64)),
        ("registry_sidecars".into(), Value::Int(sidecar_ids.iter().filter(|id| registry_ids.contains(id)).count() as i64)),
        ("indexed_sidecars".into(), Value::Int(sidecar_ids.iter().filter(|id| index_ids.contains(id)).count() as i64)),
        ("domains".into(), Value::Map(domains.into_iter().map(|(k, v)| (k, Value::Int(v))).collect())),
        ("source_tiers".into(), Value::Map(tiers.into_iter().map(|(k, v)| (k, Value::Int(v))).collect())),
        ("route_counts".into(), Value::Map(route_counts(&registry_text).into_iter().map(|(k, v)| (k, Value::Int(v))).collect())),
        ("top_lexicon_links".into(), Value::List(link_counts.into_iter().take(20).map(|(k, v)| Value::List(vec![Value::Str(k), Value::Int(v)])).collect())),
        ("manifest_coverage".into(), Value::Map(coverage)),
        ("unmanifested_sidecars".into(), Value::List(sidecar_ids.iter().filter(|id| !manifest_ids.contains(id)).cloned().map(Value::Str).collect())),
        ("manifest_ids_without_sidecars".into(), Value::List(manifest_ids.iter().filter(|id| !sidecar_ids.contains(id)).cloned().map(Value::Str).collect())),
        ("registry_ids_without_sidecars".into(), Value::List(registry_ids.iter().filter(|id| !sidecar_ids.contains(id)).cloned().map(Value::Str).collect())),
        ("sidecars_not_in_registry".into(), Value::List(sidecar_ids.iter().filter(|id| !registry_ids.contains(id)).cloned().map(Value::Str).collect())),
        ("sidecars_not_in_index".into(), Value::List(sidecar_ids.iter().filter(|id| !index_ids.contains(id)).cloned().map(Value::Str).collect())),
        ("index_references_without_sidecars".into(), Value::List(index_ids.iter().filter(|id| !sidecar_ids.contains(id)).cloned().map(Value::Str).collect())),
        ("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())),
        ("warnings".into(), Value::List(vec![])),
    ])
}

fn main() {
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        println!("usage: audit_corpus_coverage.py [-h] [--output OUTPUT]");
        println!();
        println!("Audit corpus coverage.");
        println!();
        println!("options:");
        println!("  -h, --help       show this help message and exit");
        println!("  --output OUTPUT");
        return;
    }
    let report = build_report(&skill_root());
    let text = format!("{}\n", dumps_indent2(&report));
    let dest = flag_value(&args, "--output").unwrap_or_else(|| skill_root().join("out/kubrick/corpus-coverage.json").display().to_string());
    let _ = write_text(&dest, &text);
    print!("{text}");
    let failed = report.get("errors").and_then(|v| v.as_list()).map(|v| !v.is_empty()).unwrap_or(false);
    std::process::exit(if failed { 1 } else { 0 });
}
