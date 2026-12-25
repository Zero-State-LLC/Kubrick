include!("../common.rs");
include!("../path_safety.rs");
include!("../yaml_print.rs");
use std::io::Read;

const STOP_WORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "an", "and", "any", "are", "as", "at", "be", "been", "before", "being", "but", "by", "can", "could", "did",
    "do", "does", "for", "from", "had", "has", "have", "he", "her", "hers", "him", "his", "how", "i", "if", "in", "into", "is", "it", "its", "just", "may",
    "me", "might", "more", "most", "my", "no", "nor", "not", "now", "of", "off", "on", "once", "only", "or", "other", "our", "out", "over", "own",
    "same", "she", "should", "so", "some", "such", "than", "that", "the", "their", "them", "then", "there", "these", "they", "this",
    "those", "through", "to", "too", "under", "until", "up", "very", "was", "we", "were", "what", "when", "where", "which", "while", "who",
    "whom", "why", "will", "with", "would", "you", "your",
];
const THRESHOLD: f64 = 0.55;
const MAX_SUPPORTING: usize = 2;
const MIN_DRAMATIC_FIT: f64 = 0.15;
const SELECTION_POLICY: &str = "stopwords-v2+min-dramatic-fit-0.15+primary-first";
const COLLISION_TYPES: &[&str] = &[
    "PROHIBITED", "REDUNDANT", "CONTRADICTORY", "CULTURALLY_INCOMPATIBLE", "RHYTHMICALLY_OVERLAPPING",
    "PAYOFF_COMPETITION", "OWNERSHIP_CONFLICT", "GEOMETRY_RESET", "RESIDUE_ERASURE", "AUTHORITY_PROMOTION", "PROVIDER_SEMANTIC_DROP",
];
const HARD_FAIL: &[&str] = &[
    "PROHIBITED", "CONTRADICTORY", "CULTURALLY_INCOMPATIBLE", "OWNERSHIP_CONFLICT", "AUTHORITY_PROMOTION", "PROVIDER_SEMANTIC_DROP",
];

fn sibling(name: &str) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(name);
            if candidate.is_file() { return candidate; }
        }
    }
    PathBuf::from("/tmp/kubrick-rewrite-bin").join(name)
}

fn out_dir(parts: &[&str]) -> PathBuf {
    let mut args = vec!["--call".to_string(), "kubrick_out_dir".to_string()];
    args.extend(parts.iter().map(|p| (*p).to_string()));
    let output = std::process::Command::new(sibling("artifact_paths")).args(&args).output()
        .unwrap_or_else(|_| { eprintln!("retrieve_symbolic_patterns could not run artifact_paths"); std::process::exit(1); });
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        std::process::exit(output.status.code().unwrap_or(4));
    }
    PathBuf::from(String::from_utf8_lossy(&output.stdout).trim())
}

fn write_artifact(dir: &Path, name: &str, payload: &str) -> PathBuf {
    let output = std::process::Command::new(sibling("artifact_paths"))
        .args(["--call", "write_json_artifact", "--dir", &dir.display().to_string(), "--name", name, "--payload", payload])
        .output()
        .unwrap_or_else(|_| { eprintln!("retrieve_symbolic_patterns could not write artifact"); std::process::exit(1); });
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        std::process::exit(output.status.code().unwrap_or(4));
    }
    PathBuf::from(String::from_utf8_lossy(&output.stdout).trim())
}

fn py_round4(value: f64) -> f64 {
    let scaled = value * 10000.0;
    let floor = scaled.floor();
    let frac = scaled - floor;
    let rounded = if (frac - 0.5).abs() < 1e-8 {
        if (floor as i64) % 2 == 0 { floor } else { floor + 1.0 }
    } else if frac > 0.5 { floor + 1.0 } else { floor };
    rounded / 10000.0
}

fn num(n: f64) -> Value {
    if n.fract() == 0.0 && n.is_finite() { Value::Float(n) } else { Value::Float(n) }
}

fn json_escape_ascii(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 || (c as u32) > 126 => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) { out.push_str(&format!("\\u{unit:04x}")); }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn canonical_json(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => format!("[{}]", items.iter().map(canonical_json).collect::<Vec<_>>().join(",")),
        Value::Map(items) => {
            let mut keys: Vec<_> = items.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            format!("{{{}}}", keys.iter().map(|(k, val)| format!("{}:{}", json_escape_ascii(k), canonical_json(val))).collect::<Vec<_>>().join(","))
        }
    }
}

fn dumps_receipt(v: &Value) -> String {
    dumps_indent_ascii(v, 0)
}

fn dumps_indent_ascii(v: &Value, level: usize) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => {
            if items.is_empty() { return "[]".into(); }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&dumps_indent_ascii(item, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push(']');
            out
        }
        Value::Map(items) => {
            if items.is_empty() { return "{}".into(); }
            let mut out = String::from("{\n");
            for (i, (k, val)) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&json_escape_ascii(k));
                out.push_str(": ");
                out.push_str(&dumps_indent_ascii(val, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push('}');
            out
        }
    }
}

fn tokens(value: &Value) -> Vec<String> {
    let text = match value {
        Value::List(items) => items.iter().map(py_str).collect::<Vec<_>>().join(" "),
        other => py_str(other),
    };
    let normalized = text.to_lowercase().replace('-', " ").replace('_', " ");
    let mut found = Vec::new();
    let mut cur = String::new();
    for ch in normalized.chars() {
        if ch.is_ascii_alphanumeric() { cur.push(ch); }
        else if !cur.is_empty() {
            if !STOP_WORDS.contains(&cur.as_str()) && !found.iter().any(|t| t == &cur) { found.push(cur.clone()); }
            cur.clear();
        }
    }
    if !cur.is_empty() && !STOP_WORDS.contains(&cur.as_str()) && !found.iter().any(|t| t == &cur) { found.push(cur); }
    found
}

fn overlap(query: &Value, candidate: &Value) -> f64 {
    let q = tokens(query);
    let c = tokens(candidate);
    if q.is_empty() || c.is_empty() { return 0.0; }
    let hit = q.iter().filter(|t| c.iter().any(|u| u == *t)).count();
    hit as f64 / q.len().max(1) as f64
}

fn as_f64(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    }
}

fn load_path(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|_| emit_missing(&path.display().to_string()));
    if path.extension().and_then(|s| s.to_str()) == Some("json") {
        parse_json(&text).unwrap_or(Value::Map(vec![]))
    } else {
        parse_yaml(&text).unwrap_or(Value::Map(vec![]))
    }
}

fn load_all_patterns() -> Vec<Value> {
    let root = skill_root().join("references/patterns");
    let mut patterns = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() { stack.push(path); continue; }
            if path.extension().and_then(|s| s.to_str()) != Some("json") { continue; }
            let pattern = load_path(&path);
            if pattern.get("pattern_id").map(|v| v.truthy()).unwrap_or(false) {
                patterns.push(pattern);
            }
        }
    }
    patterns
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::List(items)) => items.iter().map(py_str).collect(),
        _ => vec![],
    }
}

fn sorted_unique(items: Vec<String>) -> Vec<String> {
    let mut out = items;
    out.sort();
    out.dedup();
    out
}

fn ledger_snapshot(brief: &Value) -> Value {
    let ledger = brief.get("symbolic_ledger").cloned().unwrap_or(Value::Map(vec![]));
    let mut active = match ledger.get("active_motifs") {
        Some(v) => v.clone(),
        None => brief.get("active_project_motifs").cloned().unwrap_or(Value::List(vec![])),
    };
    if let Value::List(items) = &active {
        if items.first().map(|v| v.as_map().is_some()).unwrap_or(false) {
            active = Value::List(items.iter().map(|x| Value::Str(x.get("motif_id").map(py_str).unwrap_or_default())).collect());
        }
    }
    let prohibited = match ledger.get("prohibited_motifs") {
        Some(v) => string_list(Some(v)),
        None => string_list(brief.get("prohibited_patterns")),
    };
    Value::Map(vec![
        ("active".into(), Value::List(sorted_unique(string_list(Some(&active))).into_iter().map(Value::Str).collect())),
        ("retired".into(), Value::List(sorted_unique(string_list(ledger.get("retired_motifs"))).into_iter().map(Value::Str).collect())),
        ("prohibited".into(), Value::List(sorted_unique(prohibited).into_iter().map(Value::Str).collect())),
        ("unresolved_payoffs".into(), Value::List(sorted_unique(string_list(ledger.get("unresolved_payoffs"))).into_iter().map(Value::Str).collect())),
        ("saturation_score".into(), num(as_f64(ledger.get("saturation_score")).unwrap_or(0.0))),
        ("symbolic_debt".into(), num(as_f64(ledger.get("symbolic_debt")).unwrap_or(0.0))),
        ("collisions".into(), ledger.get("collisions").cloned().unwrap_or(Value::List(vec![]))),
        ("prohibited_cultural_scopes".into(), ledger.get("prohibited_cultural_scopes").cloned().unwrap_or(Value::List(vec![]))),
    ])
}

fn cache_key(brief: &Value, ledger: &Value) -> String {
    let payload = Value::Map(vec![
        ("brief".into(), brief.clone()),
        ("ledger".into(), ledger.clone()),
        ("policy".into(), Value::Str(SELECTION_POLICY.into())),
    ]);
    sha256_hex(canonical_json(&payload).as_bytes())[..24].to_string()
}

fn production_cost(pattern: &Value) -> f64 {
    match pattern.get("production_cost") {
        Some(Value::Int(n)) => (*n as f64).clamp(0.0, 1.0),
        Some(Value::Float(n)) => n.clamp(0.0, 1.0),
        Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        Some(Value::Str(s)) => match s.trim().to_lowercase().as_str() {
            "minimal" => 0.15, "low" => 0.3, "medium" => 0.55, "high" => 0.8, "very-high" => 0.95, _ => 0.5,
        },
        Some(Value::Map(items)) => {
            let values: Vec<f64> = items.iter().filter_map(|(_, v)| as_f64(Some(v)).or_else(|| match v { Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }), _ => None })).collect();
            if values.is_empty() { 0.5 } else { values.iter().sum::<f64>() / values.len() as f64 }
        }
        _ => 0.5,
    }
}

fn detect_collisions(pattern: &Value, ledger: &Value) -> Vec<Value> {
    let mut collisions = Vec::new();
    let text = canonical_json(pattern).to_lowercase();
    let pid = pattern.get("pattern_id").map(py_str).unwrap_or_default();
    for prohibited in string_list(ledger.get("prohibited")) {
        let prohibited_text = prohibited.to_lowercase();
        if prohibited_text == pid.to_lowercase() || text.contains(&prohibited_text) {
            collisions.push(Value::Map(vec![("type".into(), Value::Str("PROHIBITED".into())), ("with".into(), Value::Str(prohibited))]));
        }
    }
    for active in string_list(ledger.get("active")) {
        if text.contains(&active.to_lowercase()) || active.to_lowercase() == pid.to_lowercase() {
            collisions.push(Value::Map(vec![("type".into(), Value::Str("REDUNDANT".into())), ("with".into(), Value::Str(active))]));
        }
    }
    if let Some(Value::List(items)) = ledger.get("collisions") {
        for collision in items {
            if collision.as_map().is_none() { continue; }
            let kind = collision.get("type").map(py_str).unwrap_or_default();
            let participants = string_list(collision.get("patterns"));
            if COLLISION_TYPES.contains(&kind.as_str()) && participants.iter().any(|p| p == &pid) {
                let mut others: Vec<String> = participants.into_iter().filter(|p| p != &pid).collect();
                others.sort();
                collisions.push(Value::Map(vec![("type".into(), Value::Str(kind)), ("with".into(), Value::Str(others.join(",")))]));
            }
        }
    }
    let cultural = tokens(pattern.get("cultural_scope").unwrap_or(&Value::List(vec![])));
    let banned = tokens(ledger.get("prohibited_cultural_scopes").unwrap_or(&Value::List(vec![])));
    if cultural.iter().any(|t| banned.iter().any(|b| b == t)) {
        collisions.push(Value::Map(vec![("type".into(), Value::Str("CULTURALLY_INCOMPATIBLE".into())), ("with".into(), Value::Str("prohibited cultural scope".into()))]));
    }
    collisions
}

fn concat_lists(pattern: &Value, keys: &[&str]) -> Value {
    let mut items = Vec::new();
    for key in keys {
        match pattern.get(*key) {
            Some(Value::List(list)) => items.extend(list.clone()),
            Some(other) if *key == "transferable_structure" => items.push(other.clone()),
            None if *key == "transferable_structure" => items.push(Value::Str(String::new())),
            _ => {}
        }
    }
    Value::List(items)
}

fn score_pattern(pattern: &Value, brief: &Value, ledger: &Value) -> Value {
    let dq = Value::List(vec![
        brief.get("dramatic_problem").cloned().unwrap_or(Value::Str(String::new())),
        brief.get("desired_state_change").cloned().unwrap_or(Value::Str(String::new())),
        brief.get("symbolic_intent").cloned().unwrap_or(Value::Str(String::new())),
    ]);
    let dc = concat_lists(pattern, &["dramatic_operations", "transformation_grammars", "transferable_structure"]);
    let dramatic_fit = overlap(&dq, &dc);
    let character_fit = overlap(&Value::List(vec![
        brief.get("character_state").cloned().unwrap_or(Value::Str(String::new())),
        brief.get("character_pressure").cloned().unwrap_or(Value::Str(String::new())),
    ]), &dc);
    let format_hit = pattern.get("applicable_formats").and_then(|v| v.as_list()).map(|items| items.iter().any(|item| item == brief.get("format").unwrap_or(&Value::Null))).unwrap_or(false);
    let genre = brief.get("genre").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    let genre_hit = pattern.get("applicable_genres").and_then(|v| v.as_list()).map(|items| items.iter().any(|g| py_str(g).to_lowercase() == genre)).unwrap_or(false);
    let cinematic_fit = overlap(brief.get("preferred_encoding_vectors").unwrap_or(&Value::List(vec![])), pattern.get("cinematic_affordances").unwrap_or(&Value::List(vec![])))
        .max(if format_hit { 0.8 } else { 0.0 })
        .max(if genre_hit { 0.8 } else { 0.0 });
    let cultural_fit = if brief.get("cultural_context").map(|v| v.truthy()).unwrap_or(false) {
        overlap(brief.get("cultural_context").unwrap(), pattern.get("cultural_scope").unwrap_or(&Value::List(vec![])))
    } else { 0.65 };
    let source_quality = match pattern.get("source_tier").and_then(|v| v.as_str()).unwrap_or("POPULAR") {
        "PRIMARY" => 0.95, "SCHOLARLY" => 0.85, "PRACTITIONER" => 0.75, "COMPARATIVE" => 0.65, _ => 0.5,
    };
    let mutation = pattern.get("mutation_requirements").cloned().unwrap_or(Value::Map(vec![]));
    let mutation_potential = if mutation.get("required").map(|v| v.truthy()).unwrap_or(false) && mutation.get("variables").map(|v| v.truthy()).unwrap_or(false) { 0.95 } else { 0.35 };
    let active_text = string_list(ledger.get("active")).join(" ").to_lowercase();
    let redundant = tokens(pattern.get("title").unwrap_or(&Value::Str(String::new()))).iter().any(|t| active_text.contains(t));
    let saturation = as_f64(ledger.get("saturation_score")).unwrap_or(0.0);
    let debt = as_f64(ledger.get("symbolic_debt")).unwrap_or(0.0);
    let continuity = (0.9 - if redundant { 0.35 } else { 0.0 } - (saturation * 0.35).min(0.5) - (debt * 0.25).min(0.4)).max(0.0);
    let unresolved = ledger.get("unresolved_payoffs").cloned().unwrap_or(Value::List(vec![]));
    let payoff = if unresolved.as_list().map(|i| i.is_empty()).unwrap_or(true) { 0.75 } else { (0.4 + overlap(&unresolved, &dc)).min(1.0) };
    let components = [
        ("dramatic_fit", dramatic_fit),
        ("character_fit", character_fit),
        ("cinematic_fit", cinematic_fit),
        ("cultural_fit", cultural_fit),
        ("source_quality", source_quality),
        ("mutation_potential", mutation_potential),
        ("continuity_compatibility", continuity),
        ("payoff_compatibility", payoff),
    ];
    let weights = [0.24, 0.10, 0.12, 0.10, 0.10, 0.14, 0.10, 0.10];
    let mut total: f64 = components.iter().zip(weights).map(|((_, v), w)| v * w).sum();
    let cost = production_cost(pattern);
    if let Some(budget) = as_f64(brief.get("production_cost_ceiling")) {
        if cost > budget { total -= (cost - budget).min(0.35); }
    }
    let collisions = detect_collisions(pattern, ledger);
    if collisions.iter().any(|c| HARD_FAIL.contains(&c.get("type").and_then(|v| v.as_str()).unwrap_or(""))) {
        total = 0.0;
    } else {
        total -= (0.08 * collisions.len() as f64).min(0.3);
    }
    Value::Map(vec![
        ("pattern_id".into(), pattern.get("pattern_id").cloned().unwrap_or(Value::Null)),
        ("total_score".into(), num(py_round4(total.clamp(0.0, 1.0)))),
        ("score_components".into(), Value::Map(components.iter().map(|(k, v)| ((*k).to_string(), num(py_round4(*v)))).collect())),
        ("collisions".into(), Value::List(collisions)),
        ("production_cost_score".into(), num(py_round4(cost))),
        ("provenance_refs".into(), pattern.get("source_refs").cloned().unwrap_or(Value::List(vec![]))),
        ("mutation_requirements".into(), mutation),
        ("lexicon_links".into(), pattern.get("lexicon_links").cloned().unwrap_or(Value::List(vec![]))),
    ])
}

fn dramatic_fit_of(item: &Value) -> f64 {
    as_f64(item.get("score_components").and_then(|c| c.get("dramatic_fit"))).unwrap_or(0.0)
}

fn selection_eligible(item: &Value) -> bool {
    let Some(score) = as_f64(item.get("total_score")) else { return false };
    score >= THRESHOLD && dramatic_fit_of(item) >= MIN_DRAMATIC_FIT
}

fn reason_vector(ranked: &[Value], ledger: &Value) -> Vec<String> {
    if ranked.is_empty() { return vec!["NO_EXECUTABLE_PATTERNS".into()]; }
    let top = &ranked[0];
    let c = top.get("score_components").cloned().unwrap_or(Value::Map(vec![]));
    let mut reasons = Vec::new();
    if as_f64(c.get("dramatic_fit")).unwrap_or(0.0) < MIN_DRAMATIC_FIT { reasons.push("LOW_DRAMATIC_FIT".into()); }
    if as_f64(c.get("mutation_potential")).unwrap_or(0.0) < 0.6 { reasons.push("LOW_MUTATION_POTENTIAL".into()); }
    if as_f64(c.get("continuity_compatibility")).unwrap_or(0.0) < 0.5 { reasons.push("SATURATION_OR_SYMBOLIC_DEBT".into()); }
    if as_f64(c.get("cultural_fit")).unwrap_or(0.0) < 0.25 { reasons.push("LOW_CULTURAL_FIT".into()); }
    if as_f64(top.get("production_cost_score")).unwrap_or(0.0) > 0.8 { reasons.push("HIGH_PRODUCTION_COST".into()); }
    let mut kinds: Vec<String> = top.get("collisions").and_then(|v| v.as_list()).map(|items| items.iter().filter_map(|i| i.get("type").map(py_str)).collect()).unwrap_or_default();
    kinds.sort();
    kinds.dedup();
    reasons.extend(kinds);
    if as_f64(ledger.get("saturation_score")).unwrap_or(0.0) >= 0.85 { reasons.push("SYMBOLIC_OVERLOAD".into()); }
    if reasons.is_empty() { vec!["BELOW_CONFIDENCE_THRESHOLD".into()] } else { reasons }
}

fn gap_report(brief: &Value, ranked: &[Value]) -> Value {
    let top = ranked.first();
    let weak: Vec<String> = if top.is_none() {
        vec!["dramatic".into(), "character".into(), "cinematic".into(), "cultural".into(), "mutation".into()]
    } else {
        top.unwrap().get("score_components").and_then(|v| v.as_map()).map(|items| {
            items.iter().filter(|(_, v)| as_f64(Some(v)).unwrap_or(0.0) < 0.35).map(|(k, _)| {
                k.replace("_fit", "").replace("_potential", "")
            }).collect::<Vec<_>>()
        }).unwrap_or_default()
    };
    let tokens = tokens(brief.get("dramatic_problem").unwrap_or(&Value::Str(String::new())));
    let mut recommended = string_list(brief.get("requested_domains"));
    if tokens.iter().any(|t| t == "sound") { recommended.push("sound".into()); }
    if tokens.iter().any(|t| t == "threshold") { recommended.push("ritual-liminal".into()); }
    recommended.sort();
    recommended.dedup();
    Value::Map(vec![
        ("dramatic_problem".into(), brief.get("dramatic_problem").cloned().unwrap_or(Value::Null)),
        ("coverage_strength".into(), num(top.and_then(|t| as_f64(t.get("total_score"))).map(py_round4).unwrap_or(0.0))),
        ("weak_dimensions".into(), Value::List(weak.into_iter().map(Value::Str).collect())),
        ("recommended_domains".into(), Value::List(recommended.into_iter().map(Value::Str).collect())),
    ])
}

fn receipt_ranking(ranked: &[Value], primary: Option<&Value>, supporting: &[Value]) -> Vec<Value> {
    let Some(primary) = primary else { return vec![] };
    let mut chosen = vec![primary.clone()];
    chosen.extend(supporting.iter().cloned());
    let ids: Vec<String> = chosen.iter().filter_map(|item| item.get("pattern_id").map(py_str)).collect();
    for item in ranked {
        let id = item.get("pattern_id").map(py_str).unwrap_or_default();
        if !ids.iter().any(|known| known == &id) { chosen.push(item.clone()); }
    }
    chosen.into_iter().take(8).collect()
}

fn selection_fields(ranked: &[Value], ledger: &Value) -> Vec<(String, Value)> {
    let eligible: Vec<Value> = ranked.iter().filter(|item| selection_eligible(item)).cloned().collect();
    let primary = eligible.first().cloned();
    let supporting = eligible.iter().skip(1).take(MAX_SUPPORTING).cloned().collect::<Vec<_>>();
    vec![
        ("selected_primary_grammar".into(), primary.as_ref().and_then(|p| p.get("pattern_id").cloned()).unwrap_or(Value::Null)),
        ("selected_supporting_grammars".into(), Value::List(supporting.iter().filter_map(|item| item.get("pattern_id").cloned()).collect())),
        ("ranked_patterns".into(), Value::List(receipt_ranking(ranked, primary.as_ref(), &supporting))),
        ("confidence".into(), primary.as_ref().and_then(|p| p.get("total_score").cloned()).unwrap_or(num(0.0))),
        ("status".into(), Value::Str(if primary.is_some() { "SELECTED".into() } else { "NOT_COMPUTABLE".into() })),
        ("reason_vector".into(), Value::List(if primary.is_some() { vec![] } else { reason_vector(ranked, ledger).into_iter().map(Value::Str).collect() })),
    ]
}

fn utc_timestamp() -> String {
    let output = std::process::Command::new(sibling("provenance")).args(["--call", "utc_timestamp", "--json", "{}"]).output();
    output.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn build_receipt(brief: &Value, ranked: &[Value], ledger: &Value) -> Value {
    let mut rejected = Vec::new();
    for item in ranked {
        let reasons: Vec<String> = item.get("collisions").and_then(|v| v.as_list()).map(|items| {
            items.iter().filter_map(|c| c.get("type").and_then(|v| v.as_str()).filter(|t| HARD_FAIL.contains(t)).map(|t| t.to_string())).collect()
        }).unwrap_or_default();
        if !reasons.is_empty() {
            rejected.push(Value::Map(vec![
                ("pattern_id".into(), item.get("pattern_id").cloned().unwrap_or(Value::Null)),
                ("reason".into(), Value::Str(reasons.join(", "))),
            ]));
        }
    }
    let mut inner = vec![
        ("request_hash".into(), Value::Str(cache_key(brief, ledger))),
        ("algorithm".into(), Value::Str("deterministic-v0.11".into())),
        ("timestamp".into(), Value::Str(utc_timestamp())),
    ];
    let mut fields = selection_fields(ranked, ledger);
    // rejected_patterns sits after ranked_patterns in the Python receipt.
    let ranked_at = fields.iter().position(|(k, _)| k == "ranked_patterns").unwrap_or(fields.len());
    fields.insert(ranked_at + 1, ("rejected_patterns".into(), Value::List(rejected)));
    inner.extend(fields);
    inner.push(("pattern_gap_report".into(), gap_report(brief, ranked)));
    inner.push(("ledger_snapshot".into(), ledger.clone()));
    inner.push(("brief".into(), brief.clone()));
    Value::Map(vec![("retrieval_receipt".into(), Value::Map(inner))])
}

fn stamp() -> String {
    let output = std::process::Command::new("date").args(["-u", "+%Y%m%d-%H%M%S"]).output();
    output.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn help_text() -> &'static str {
    "usage: retrieve_symbolic_patterns.py [-h] [--brief BRIEF] [--no-cache]\n                                     [--gap-report-only]\n\noptions:\n  -h, --help         show this help message and exit\n  --brief BRIEF\n  --no-cache\n  --gap-report-only\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("usage: retrieve_symbolic_patterns.py [-h] [--brief BRIEF] [--no-cache]\n                                     [--gap-report-only]\n");
    eprintln!("retrieve_symbolic_patterns.py: error: {message}");
    std::process::exit(2);
}

fn emit_missing(path: &str) -> ! {
    let root = skill_root();
    let script = root.join("scripts/retrieve_symbolic_patterns.py");
    let module = root.join("src/kubrick/corpus/retrieve_symbolic_patterns.py");
    let probe = format!("import traceback\nfrom pathlib import Path\ntry:\n    Path({path:?}).open('r', encoding='utf-8')\nexcept Exception:\n    print(traceback.format_exc(), end='')\n");
    let pathlib = std::process::Command::new("python3").args(["-c", &probe]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let body = pathlib.lines().skip_while(|line| !line.contains("pathlib.py")).collect::<Vec<_>>().join("\n");
    let version = std::process::Command::new("python3").args(["-c", "import sys; print(sys.version_info[1])"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let main_caret = if version == "13" { "    ^^^^^^\n" } else { "" };
    eprint!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    runpy.run_module(\"kubrick.corpus.retrieve_symbolic_patterns\", run_name=\"__main__\")\n  File \"<frozen runpy>\", line 229, in run_module\n  File \"<frozen runpy>\", line 88, in _run_code\n  File \"{}\", line 410, in <module>\n    main()\n{}  File \"{}\", line 384, in main\n    brief = read_brief(a.brief)\n            ^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line 315, in read_brief\n    return _load(Path(path)) if path else yaml.safe_load(sys.stdin.read()) or {{}}\n           ^^^^^^^^^^^^^^^^^\n  File \"{}\", line 108, in _load\n    with path.open(\"r\", encoding=\"utf-8\") as h:\n         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n{}\n",
        script.display(), module.display(), main_caret, module.display(), module.display(), module.display(),
        body
    );
    std::process::exit(1);
}

fn main() {
    let yaml_ok = std::process::Command::new("python3").args(["-c", "import yaml"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if !yaml_ok {
        eprintln!("pyyaml required. pip install pyyaml");
        std::process::exit(1);
    }
    let argv = args();
    if let Some(call) = flag_value(&argv, "--call") {
        let raw = flag_value(&argv, "--json").unwrap_or_else(|| "{}".into());
        let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
        let result = match call.as_str() {
            "tokens" => Value::List(tokens(payload.get("value").unwrap_or(&Value::Null)).into_iter().map(Value::Str).collect()),
            "ledger_snapshot" => ledger_snapshot(payload.get("brief").unwrap_or(&Value::Map(vec![]))),
            "load_all_patterns" => Value::List(load_all_patterns()),
            "score_pattern" => score_pattern(
                payload.get("pattern").unwrap_or(&Value::Map(vec![])),
                payload.get("brief").unwrap_or(&Value::Map(vec![])),
                payload.get("ledger").unwrap_or(&Value::Map(vec![])),
            ),
            "gap_report" => gap_report(
                payload.get("brief").unwrap_or(&Value::Map(vec![])),
                payload.get("ranked").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]),
            ),
            "selection_fields" => Value::Map(selection_fields(
                payload.get("ranked").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]),
                payload.get("ledger").unwrap_or(&Value::Map(vec![])),
            )),
            "receipt_ranking" => Value::List(receipt_ranking(
                payload.get("ranked").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]),
                payload.get("primary").filter(|v| !matches!(v, Value::Null)),
                payload.get("supporting").and_then(|v| v.as_list()).map(|v| v.as_slice()).unwrap_or(&[]),
            )),
            _ => Value::Null,
        };
        println!("{}", dumps_indent2(&result));
        return;
    }
    if flag_present(&argv, "-h") || flag_present(&argv, "--help") {
        print!("{}", help_text());
        return;
    }
    let mut brief_path = None;
    let mut no_cache = false;
    let mut gap_only = false;
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--brief" => {
                i += 1;
                if i >= argv.len() { usage_error("argument --brief: expected one argument"); }
                brief_path = Some(argv[i].clone());
            }
            "--no-cache" => no_cache = true,
            "--gap-report-only" => gap_only = true,
            other => usage_error(&format!("unrecognized arguments: {other}")),
        }
        i += 1;
    }
    let brief = if let Some(path) = brief_path {
        load_path(Path::new(&path))
    } else {
        let mut text = String::new();
        let _ = io::stdin().read_to_string(&mut text);
        parse_yaml(&text).unwrap_or(Value::Map(vec![]))
    };
    let ledger = ledger_snapshot(&brief);
    let key = cache_key(&brief, &ledger);
    let cache = out_dir(&["retrieval", "cache"]).join(format!("{key}.json"));
    if !no_cache && cache.exists() {
        let mut receipt = load_path(&cache);
        if let Value::Map(map) = &mut receipt {
            if let Some((_, Value::Map(inner))) = map.iter_mut().find(|(k, _)| k == "retrieval_receipt") {
                map_set(inner, "cache_hit", Value::Bool(true));
            }
        }
        print!("{}", pyyaml_dump(&receipt));
        println!();
        let status = receipt.get("retrieval_receipt").and_then(|r| r.get("status")).and_then(|v| v.as_str()).unwrap_or("");
        std::process::exit(if status == "SELECTED" { 0 } else { 4 });
    }
    let mut ranked: Vec<Value> = load_all_patterns().iter().map(|pattern| score_pattern(pattern, &brief, &ledger)).collect();
    ranked.sort_by(|a, b| {
        let sa = as_f64(a.get("total_score")).unwrap_or(0.0);
        let sb = as_f64(b.get("total_score")).unwrap_or(0.0);
        sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal).then_with(|| py_str(a.get("pattern_id").unwrap_or(&Value::Null)).cmp(&py_str(b.get("pattern_id").unwrap_or(&Value::Null))))
    });
    let mut receipt = build_receipt(&brief, &ranked, &ledger);
    if let Value::Map(map) = &mut receipt {
        if let Some((_, Value::Map(inner))) = map.iter_mut().find(|(k, _)| k == "retrieval_receipt") {
            map_set(inner, "cache_hit", Value::Bool(false));
        }
    }
    if gap_only {
        let gap = receipt.get("retrieval_receipt").and_then(|r| r.get("pattern_gap_report")).cloned().unwrap_or(Value::Map(vec![]));
        print!("{}", pyyaml_dump(&gap));
        println!();
        return;
    }
    let payload = format!("{}\n", dumps_receipt(&receipt));
    let cache_path = write_artifact(cache.parent().unwrap(), &format!("{key}.json"), &payload);
    let logged = write_artifact(&out_dir(&["retrieval", "receipts"]), &format!("receipt-{key}-{}.json", stamp()), &payload);
    if let Value::Map(map) = &mut receipt {
        if let Some((_, Value::Map(inner))) = map.iter_mut().find(|(k, _)| k == "retrieval_receipt") {
            map_set(inner, "cached_to", Value::Str(cache_path.display().to_string()));
            map_set(inner, "logged_to", Value::Str(logged.display().to_string()));
        }
    }
    print!("{}", pyyaml_dump(&receipt));
    println!();
    let status = receipt.get("retrieval_receipt").and_then(|r| r.get("status")).and_then(|v| v.as_str()).unwrap_or("");
    std::process::exit(if status == "SELECTED" { 0 } else { 4 });
}
