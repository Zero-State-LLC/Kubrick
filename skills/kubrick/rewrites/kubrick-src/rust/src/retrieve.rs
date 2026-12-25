use crate::jsonutil::{python_json_dumps_canonical, python_round, sha256_hex};
use crate::paths::{find_skill_root, kubrick_out_dir, write_text};
use crate::timeutil::{utc_stamp_compact, utc_timestamp};
use crate::yamlload::load_structured;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const THRESHOLD: f64 = 0.55;
pub const MAX_SUPPORTING: usize = 2;
pub const MIN_DRAMATIC_FIT: f64 = 0.15;
pub const SELECTION_POLICY: &str = "stopwords-v2+min-dramatic-fit-0.15+primary-first";

const STOP: &[&str] = &[
    "a","about","after","all","also","an","and","any","are","as","at","be","been","before","being","but","by","can","could","did",
    "do","does","for","from","had","has","have","he","her","hers","him","his","how","i","if","in","into","is","it","its","just","may",
    "me","might","more","most","my","no","nor","not","now","of","off","on","once","only","or","other","our","out","over","own",
    "same","she","should","so","some","such","than","that","the","their","them","then","there","these","they","this",
    "those","through","to","too","under","until","up","very","was","we","were","what","when","where","which","while","who",
    "whom","why","will","with","would","you","your",
];

const HARD_FAIL: &[&str] = &[
    "PROHIBITED","CONTRADICTORY","CULTURALLY_INCOMPATIBLE","OWNERSHIP_CONFLICT","AUTHORITY_PROMOTION","PROVIDER_SEMANTIC_DROP",
];
const COLLISION_TYPES: &[&str] = &[
    "PROHIBITED","REDUNDANT","CONTRADICTORY","CULTURALLY_INCOMPATIBLE","RHYTHMICALLY_OVERLAPPING","PAYOFF_COMPETITION",
    "OWNERSHIP_CONFLICT","GEOMETRY_RESET","RESIDUE_ERASURE","AUTHORITY_PROMOTION","PROVIDER_SEMANTIC_DROP",
];

pub fn tokens_of(value: &Value) -> HashSet<String> {
    let text = match value {
        Value::Array(items) => items.iter().map(value_to_string).collect::<Vec<_>>().join(" "),
        other => value_to_string(other),
    };
    let normalized = text.to_lowercase().replace('-', " ").replace('_', " ");
    let re = Regex::new(r"[a-z0-9]+").unwrap();
    re.find_iter(&normalized)
        .map(|m| m.as_str().to_string())
        .filter(|t| !STOP.contains(&t.as_str()))
        .collect()
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        other => other.to_string(),
    }
}

pub fn overlap(query: &Value, candidate: &Value) -> f64 {
    let q = tokens_of(query);
    let c = tokens_of(candidate);
    if q.is_empty() || c.is_empty() { 0.0 } else { q.intersection(&c).count() as f64 / (q.len().max(1) as f64) }
}

pub fn load_all_patterns() -> Vec<Value> {
    let dir = find_skill_root().join("references/patterns");
    let mut files = Vec::new();
    walk_json(&dir, &mut files);
    let mut out = Vec::new();
    for path in files {
        if let Ok(v) = load_structured(&path) {
            if v.get("pattern_id").and_then(|x| x.as_str()).is_some() {
                out.push(v);
            }
        }
    }
    out
}

fn walk_json(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return; };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() { walk_json(&p, out); }
        else if p.extension().and_then(|s| s.to_str()) == Some("json") { out.push(p); }
    }
}

pub fn ledger_snapshot(brief: &Value) -> Value {
    let ledger = brief.get("symbolic_ledger").cloned().unwrap_or(json!({}));
    let mut active = ledger.get("active_motifs").cloned().unwrap_or_else(|| brief.get("active_project_motifs").cloned().unwrap_or(json!([])));
    if let Some(arr) = active.as_array() {
        if arr.first().map(|x| x.is_object()).unwrap_or(false) {
            active = json!(arr.iter().map(|x| x.get("motif_id").and_then(|v| v.as_str()).unwrap_or("")).collect::<Vec<_>>());
        }
    }
    let mut active_set: Vec<String> = active.as_array().map(|a| a.iter().map(value_to_string).collect()).unwrap_or_default();
    active_set.sort(); active_set.dedup();
    let mut retired: Vec<String> = ledger.get("retired_motifs").and_then(|v| v.as_array()).map(|a| a.iter().map(value_to_string).collect()).unwrap_or_default();
    retired.sort(); retired.dedup();
    let prohibited_src = ledger.get("prohibited_motifs").cloned().unwrap_or_else(|| brief.get("prohibited_patterns").cloned().unwrap_or(json!([])));
    let mut prohibited: Vec<String> = prohibited_src.as_array().map(|a| a.iter().map(value_to_string).collect()).unwrap_or_default();
    prohibited.sort(); prohibited.dedup();
    let mut unresolved: Vec<String> = ledger.get("unresolved_payoffs").and_then(|v| v.as_array()).map(|a| a.iter().map(value_to_string).collect()).unwrap_or_default();
    unresolved.sort(); unresolved.dedup();
    json!({
        "active": active_set,
        "retired": retired,
        "prohibited": prohibited,
        "unresolved_payoffs": unresolved,
        "saturation_score": ledger.get("saturation_score").and_then(|v| v.as_f64()).unwrap_or(0.0),
        "symbolic_debt": ledger.get("symbolic_debt").and_then(|v| v.as_f64()).unwrap_or(0.0),
        "collisions": ledger.get("collisions").cloned().unwrap_or(json!([])),
        "prohibited_cultural_scopes": ledger.get("prohibited_cultural_scopes").cloned().unwrap_or(json!([])),
    })
}

pub fn cache_key(brief: &Value, ledger: &Value) -> String {
    let payload = json!({"brief": brief, "ledger": ledger, "policy": SELECTION_POLICY});
    sha256_hex(python_json_dumps_canonical(&payload).as_bytes())[..24].to_string()
}

fn production_cost(pattern: &Value) -> f64 {
    let raw = pattern.get("production_cost");
    match raw {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.5).max(0.0).min(1.0),
        Some(Value::String(s)) => match s.trim().to_lowercase().as_str() {
            "minimal" => 0.15, "low" => 0.3, "medium" => 0.55, "high" => 0.8, "very-high" => 0.95, _ => 0.5
        },
        Some(Value::Object(map)) => {
            let vals: Vec<f64> = map.values().filter_map(|v| v.as_f64()).collect();
            if vals.is_empty() { 0.5 } else { vals.iter().sum::<f64>() / vals.len() as f64 }
        }
        _ => 0.5,
    }
}

fn detect_collisions(pattern: &Value, ledger: &Value) -> Vec<Value> {
    let mut collisions = Vec::new();
    let text = python_json_dumps_canonical(pattern).to_lowercase();
    let pid = pattern.get("pattern_id").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(arr) = ledger.get("prohibited").and_then(|v| v.as_array()) {
        for prohibited in arr {
            let prohibited_text = value_to_string(prohibited).to_lowercase();
            if prohibited_text == pid.to_lowercase() || text.contains(&prohibited_text) {
                collisions.push(json!({"type":"PROHIBITED","with": value_to_string(prohibited)}));
            }
        }
    }
    if let Some(arr) = ledger.get("active").and_then(|v| v.as_array()) {
        for active in arr {
            let a = value_to_string(active);
            if text.contains(&a.to_lowercase()) || a.to_lowercase() == pid.to_lowercase() {
                collisions.push(json!({"type":"REDUNDANT","with": a}));
            }
        }
    }
    if let Some(arr) = ledger.get("collisions").and_then(|v| v.as_array()) {
        for collision in arr {
            if !collision.is_object() { continue; }
            let kind = collision.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let participants: BTreeSet<String> = collision.get("patterns").and_then(|v| v.as_array()).map(|a| a.iter().map(value_to_string).collect()).unwrap_or_default();
            if COLLISION_TYPES.contains(&kind) && participants.contains(pid) {
                let others: Vec<String> = participants.iter().filter(|p| p.as_str() != pid).cloned().collect();
                collisions.push(json!({"type": kind, "with": others.join(",")}));
            }
        }
    }
    let scope = tokens_of(pattern.get("cultural_scope").unwrap_or(&json!([])));
    let prohibited_scopes = tokens_of(ledger.get("prohibited_cultural_scopes").unwrap_or(&json!([])));
    if scope.intersection(&prohibited_scopes).next().is_some() {
        collisions.push(json!({"type":"CULTURALLY_INCOMPATIBLE","with":"prohibited cultural scope"}));
    }
    collisions
}

pub fn score_pattern(pattern: &Value, brief: &Value, ledger: &Value) -> Value {
    let dq = json!([brief.get("dramatic_problem").cloned().unwrap_or(json!("")), brief.get("desired_state_change").cloned().unwrap_or(json!("")), brief.get("symbolic_intent").cloned().unwrap_or(json!(""))]);
    let mut dc_items = Vec::new();
    if let Some(a) = pattern.get("dramatic_operations").and_then(|v| v.as_array()) { dc_items.extend(a.clone()); }
    if let Some(a) = pattern.get("transformation_grammars").and_then(|v| v.as_array()) { dc_items.extend(a.clone()); }
    dc_items.push(pattern.get("transferable_structure").cloned().unwrap_or(json!("")));
    let dc = Value::Array(dc_items);
    let dramatic_fit = overlap(&dq, &dc);
    let character_fit = overlap(&json!([brief.get("character_state").cloned().unwrap_or(json!("")), brief.get("character_pressure").cloned().unwrap_or(json!(""))]), &dc);
    let format_bonus = if pattern.get("applicable_formats").and_then(|v| v.as_array()).map(|a| a.iter().any(|x| x == brief.get("format").unwrap_or(&Value::Null))).unwrap_or(false) { 0.8 } else { 0.0 };
    let genre = brief.get("genre").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    let genre_bonus = if pattern.get("applicable_genres").and_then(|v| v.as_array()).map(|a| a.iter().any(|x| x.as_str().unwrap_or("").to_lowercase() == genre)).unwrap_or(false) { 0.8 } else { 0.0 };
    let cinematic_fit = overlap(brief.get("preferred_encoding_vectors").unwrap_or(&json!([])), pattern.get("cinematic_affordances").unwrap_or(&json!([]))).max(format_bonus).max(genre_bonus);
    let cultural_fit = if brief.get("cultural_context").map(|v| !v.is_null() && v.as_str() != Some("")).unwrap_or(false) {
        overlap(brief.get("cultural_context").unwrap(), pattern.get("cultural_scope").unwrap_or(&json!([])))
    } else { 0.65 };
    let source_quality = match pattern.get("source_tier").and_then(|v| v.as_str()).unwrap_or("POPULAR") {
        "PRIMARY" => 0.95, "SCHOLARLY" => 0.85, "PRACTITIONER" => 0.75, "COMPARATIVE" => 0.65, _ => 0.5
    };
    let mutation = pattern.get("mutation_requirements").cloned().unwrap_or(json!({}));
    let mutation_potential = if mutation.get("required").and_then(|v| v.as_bool()) == Some(true) && mutation.get("variables").map(|v| !v.is_null() && v.as_array().map(|a| !a.is_empty()).unwrap_or(true)).unwrap_or(false) { 0.95 } else { 0.35 };
    let active_text = ledger.get("active").and_then(|v| v.as_array()).map(|a| a.iter().map(value_to_string).collect::<Vec<_>>().join(" ").to_lowercase()).unwrap_or_default();
    let redundant = tokens_of(pattern.get("title").unwrap_or(&json!(""))).iter().any(|t| active_text.contains(t));
    let sat = ledger.get("saturation_score").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let debt = ledger.get("symbolic_debt").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let continuity = (0.9 - if redundant { 0.35 } else { 0.0 } - (sat * 0.35).min(0.5) - (debt * 0.25).min(0.4)).max(0.0);
    let unresolved = ledger.get("unresolved_payoffs").cloned().unwrap_or(json!([]));
    let payoff = if unresolved.as_array().map(|a| a.is_empty()).unwrap_or(true) { 0.75 } else { (0.4 + overlap(&unresolved, &dc)).min(1.0) };
    let components = json!({
        "dramatic_fit": dramatic_fit,
        "character_fit": character_fit,
        "cinematic_fit": cinematic_fit,
        "cultural_fit": cultural_fit,
        "source_quality": source_quality,
        "mutation_potential": mutation_potential,
        "continuity_compatibility": continuity,
        "payoff_compatibility": payoff,
    });
    let weights = [("dramatic_fit",0.24),("character_fit",0.10),("cinematic_fit",0.12),("cultural_fit",0.10),("source_quality",0.10),("mutation_potential",0.14),("continuity_compatibility",0.10),("payoff_compatibility",0.10)];
    let mut total = 0.0;
    for (k, w) in weights { total += components[k].as_f64().unwrap_or(0.0) * w; }
    let cost = production_cost(pattern);
    if let Some(budget) = brief.get("production_cost_ceiling").and_then(|v| v.as_f64()) {
        if cost > budget { total -= (cost - budget).min(0.35); }
    }
    let collisions = detect_collisions(pattern, ledger);
    if collisions.iter().any(|c| HARD_FAIL.contains(&c.get("type").and_then(|v| v.as_str()).unwrap_or(""))) {
        total = 0.0;
    } else {
        total -= (0.08 * collisions.len() as f64).min(0.3);
    }
    let rounded_components = json!({
        "dramatic_fit": python_round(dramatic_fit, 4),
        "character_fit": python_round(character_fit, 4),
        "cinematic_fit": python_round(cinematic_fit, 4),
        "cultural_fit": python_round(cultural_fit, 4),
        "source_quality": python_round(source_quality, 4),
        "mutation_potential": python_round(mutation_potential, 4),
        "continuity_compatibility": python_round(continuity, 4),
        "payoff_compatibility": python_round(payoff, 4),
    });
    json!({
        "pattern_id": pattern.get("pattern_id"),
        "total_score": python_round(total.max(0.0).min(1.0), 4),
        "score_components": rounded_components,
        "collisions": collisions,
        "production_cost_score": python_round(cost, 4),
        "provenance_refs": pattern.get("source_refs").cloned().unwrap_or(json!([])),
        "mutation_requirements": mutation,
        "lexicon_links": pattern.get("lexicon_links").cloned().unwrap_or(json!([])),
    })
}

pub fn dramatic_fit_of(item: &Value) -> f64 {
    item.get("score_components").and_then(|c| c.get("dramatic_fit")).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

pub fn selection_eligible(item: &Value) -> bool {
    item.get("total_score").and_then(|v| v.as_f64()).unwrap_or(0.0) >= THRESHOLD && dramatic_fit_of(item) >= MIN_DRAMATIC_FIT
}

pub fn reason_vector(ranked: &[Value], ledger: &Value) -> Vec<String> {
    if ranked.is_empty() { return vec!["NO_EXECUTABLE_PATTERNS".into()]; }
    let top = &ranked[0];
    let c = &top["score_components"];
    let mut reasons = Vec::new();
    if c["dramatic_fit"].as_f64().unwrap_or(0.0) < MIN_DRAMATIC_FIT { reasons.push("LOW_DRAMATIC_FIT".into()); }
    if c["mutation_potential"].as_f64().unwrap_or(0.0) < 0.6 { reasons.push("LOW_MUTATION_POTENTIAL".into()); }
    if c["continuity_compatibility"].as_f64().unwrap_or(0.0) < 0.5 { reasons.push("SATURATION_OR_SYMBOLIC_DEBT".into()); }
    if c["cultural_fit"].as_f64().unwrap_or(0.0) < 0.25 { reasons.push("LOW_CULTURAL_FIT".into()); }
    if top["production_cost_score"].as_f64().unwrap_or(0.0) > 0.8 { reasons.push("HIGH_PRODUCTION_COST".into()); }
    let mut types: Vec<String> = top.get("collisions").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|i| i.get("type").and_then(|v| v.as_str()).map(|s| s.to_string())).collect()).unwrap_or_default();
    types.sort(); types.dedup();
    reasons.extend(types);
    if ledger.get("saturation_score").and_then(|v| v.as_f64()).unwrap_or(0.0) >= 0.85 { reasons.push("SYMBOLIC_OVERLOAD".into()); }
    if reasons.is_empty() { reasons.push("BELOW_CONFIDENCE_THRESHOLD".into()); }
    reasons
}

pub fn gap_report(brief: &Value, ranked: &[Value]) -> Value {
    let top = ranked.first();
    let weak = if top.is_none() {
        json!(["dramatic","character","cinematic","cultural","mutation"])
    } else {
        let mut w = Vec::new();
        if let Some(map) = top.unwrap().get("score_components").and_then(|v| v.as_object()) {
            for (k, v) in map {
                if v.as_f64().unwrap_or(0.0) < 0.35 {
                    w.push(k.replace("_fit","").replace("_potential",""));
                }
            }
        }
        json!(w)
    };
    let tokens = tokens_of(brief.get("dramatic_problem").unwrap_or(&json!("")));
    let mut recommended: BTreeSet<String> = brief.get("requested_domains").and_then(|v| v.as_array()).map(|a| a.iter().map(value_to_string).collect()).unwrap_or_default();
    if tokens.contains("sound") { recommended.insert("sound".into()); }
    if tokens.contains("threshold") { recommended.insert("ritual-liminal".into()); }
    json!({
        "dramatic_problem": brief.get("dramatic_problem"),
        "coverage_strength": top.map(|t| t["total_score"].clone()).unwrap_or(json!(0.0)),
        "weak_dimensions": weak,
        "recommended_domains": recommended.into_iter().collect::<Vec<_>>(),
    })
}

pub fn selection_fields(ranked: &[Value], ledger: &Value, rejected: Option<Value>) -> Value {
    let eligible: Vec<Value> = ranked.iter().filter(|i| selection_eligible(i)).cloned().collect();
    let primary = eligible.first().cloned();
    let supporting: Vec<Value> = eligible.iter().skip(1).take(MAX_SUPPORTING).cloned().collect();
    let ranked_patterns = if primary.is_none() { json!([]) } else {
        let mut chosen = vec![primary.clone().unwrap()];
        chosen.extend(supporting.clone());
        let ids: HashSet<String> = chosen.iter().filter_map(|i| i.get("pattern_id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect();
        for item in ranked {
            if !ids.contains(item.get("pattern_id").and_then(|v| v.as_str()).unwrap_or("")) {
                chosen.push(item.clone());
            }
        }
        json!(chosen.into_iter().take(8).collect::<Vec<_>>())
    };
    let mut obj = serde_json::Map::new();
    obj.insert("selected_primary_grammar".into(), primary.as_ref().and_then(|p| p.get("pattern_id")).cloned().unwrap_or(Value::Null));
    obj.insert("selected_supporting_grammars".into(), json!(supporting.iter().map(|i| i.get("pattern_id").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>()));
    obj.insert("ranked_patterns".into(), ranked_patterns);
    if let Some(r) = rejected { obj.insert("rejected_patterns".into(), r); }
    obj.insert("confidence".into(), primary.as_ref().and_then(|p| p.get("total_score")).cloned().unwrap_or(json!(0.0)));
    obj.insert("status".into(), json!(if primary.is_some() { "SELECTED" } else { "NOT_COMPUTABLE" }));
    obj.insert("reason_vector".into(), if primary.is_some() { json!([]) } else { json!(reason_vector(ranked, ledger)) });
    Value::Object(obj)
}

pub fn persist(receipt: &Value, cache_directory: &Path, prefix: &str) -> (PathBuf, PathBuf) {
    let key = receipt["retrieval_receipt"]["request_hash"].as_str().unwrap_or("");
    let stamp = utc_stamp_compact();
    let payload = crate::jsonutil::python_json_dumps(receipt, Some(2), false, true) + "\n";
    let cache = cache_directory.join(format!("{}.json", key));
    let logged = kubrick_out_dir(&["retrieval", "receipts"]).join(format!("{}-{}-{}.json", prefix, key, stamp));
    let _ = write_text(&cache, &payload);
    let _ = write_text(&logged, &payload);
    (cache, logged)
}

pub fn read_brief(path: Option<String>) -> Value {
    if let Some(p) = path {
        load_structured(Path::new(&p)).unwrap_or(json!({}))
    } else {
        use std::io::Read;
        let mut buf = String::new();
        let _ = std::io::stdin().read_to_string(&mut buf);
        crate::yamlload::yaml_to_json(&buf).unwrap_or(json!({}))
    }
}

pub fn timestamp() -> String { utc_timestamp() }
