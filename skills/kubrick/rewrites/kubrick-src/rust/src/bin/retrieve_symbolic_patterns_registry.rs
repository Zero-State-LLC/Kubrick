use kcommon::cli::{arg_flag, arg_option};
use kcommon::jsonutil::{python_json_dumps_canonical, python_round, sha256_hex};
use kcommon::paths::{find_skill_root, kubrick_out_dir};
use kcommon::pyyaml::safe_dump;
use kcommon::retrieve::*;
use kcommon::yamlload::{load_mapping_path, load_structured};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};
use std::env;
use std::path::Path;

fn cache_key_reg(brief: &Value, ledger: &Value) -> String {
    let payload = json!({"algorithm":"0.11.5","policy": SELECTION_POLICY, "brief": brief, "ledger": ledger});
    sha256_hex(python_json_dumps_canonical(&payload).as_bytes())[..24].to_string()
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let brief = read_brief(arg_option(&args, "--brief"));
    let ledger = ledger_snapshot(&brief);
    let root = find_skill_root();
    let registry = load_mapping_path(&root.join("references/executable-corpus-registry.yaml")).unwrap_or(json!({}));
    let mut routes = serde_json::Map::new();
    if let Some(map) = registry.get("default_routes").and_then(|v| v.as_object()) {
        for (k, v) in map {
            let ids: HashSet<String> = v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
            routes.insert(k.clone(), json!(ids.into_iter().collect::<Vec<_>>()));
        }
    }
    let strong: HashSet<String> = registry.get("strong_defaults").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let fields = json!([
        brief.get("dramatic_problem").cloned().unwrap_or(json!("")),
        brief.get("desired_state_change").cloned().unwrap_or(json!("")),
        brief.get("symbolic_intent").cloned().unwrap_or(json!("")),
        brief.get("requested_domains").cloned().unwrap_or(json!([])),
        brief.get("preferred_encoding_vectors").cloned().unwrap_or(json!([])),
    ]);
    let tokens = tokens_of(&fields);
    let mut matched: Vec<String> = routes.keys().filter(|route| {
        let overlap = tokens_of(&json!(route));
        overlap.intersection(&tokens).next().is_some()
    }).cloned().collect();
    matched.sort();
    if arg_flag(&args, "--show-routes") {
        println!("{}", safe_dump(&json!({"matched_routes": matched})).trim_end_matches('\n'));
        println!();
        return;
    }
    let key = cache_key_reg(&brief, &ledger);
    let cache_dir = kubrick_out_dir(&["retrieval", "cache-registry"]);
    let cache = cache_dir.join(format!("{}.json", key));
    if !arg_flag(&args, "--no-cache") && arg_option(&args, "--fit-verdicts").is_none() && cache.exists() {
        let mut cached = load_structured(&cache).unwrap_or(json!({}));
        cached["retrieval_receipt"]["cache_hit"] = json!(true);
        println!("{}", safe_dump(&cached).trim_end_matches('\n'));
        println!();
        let status = cached["retrieval_receipt"]["status"].as_str().unwrap_or("");
        std::process::exit(if status == "SELECTED" { 0 } else { 4 });
    }
    let mut ranked: Vec<Value> = load_all_patterns().iter().map(|p| {
        let mut scored = score_pattern(p, &brief, &ledger);
        let pid = scored["pattern_id"].as_str().unwrap_or("").to_string();
        let mut direct: Vec<String> = matched.iter().filter(|route| {
            routes.get(*route).and_then(|v| v.as_array()).map(|a| a.iter().any(|x| x.as_str() == Some(pid.as_str()))).unwrap_or(false)
        }).cloned().collect();
        direct.sort();
        let bonus = (if direct.is_empty() { 0.0 } else { 0.08 }) + (if strong.contains(&pid) { 0.03 } else { 0.0 });
        scored["base_score"] = scored["total_score"].clone();
        scored["route_matches"] = json!(direct);
        scored["route_bonus"] = json!(python_round(bonus, 4));
        scored["strong_default"] = json!(strong.contains(&pid));
        scored["total_score"] = json!(python_round((scored["total_score"].as_f64().unwrap_or(0.0) + bonus).min(1.0), 4));
        scored
    }).collect();
    ranked.sort_by(|a, b| {
        let sa = a["total_score"].as_f64().unwrap_or(0.0);
        let sb = b["total_score"].as_f64().unwrap_or(0.0);
        sb.partial_cmp(&sa).unwrap().then(a["pattern_id"].as_str().cmp(&b["pattern_id"].as_str()))
    });
    let mut gap = gap_report(&brief, &ranked);
    gap["matched_registry_routes"] = json!(matched);
    let mut counts = serde_json::Map::new();
    for route in &matched {
        let n = routes.get(route).and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
        counts.insert(route.clone(), json!(n as i64));
    }
    gap["route_candidate_counts"] = Value::Object(counts);
    if matched.is_empty() {
        if let Some(arr) = gap.get_mut("weak_dimensions").and_then(|v| v.as_array_mut()) {
            arr.push(json!("registry_route"));
        }
    }
    let mut fields_sel = selection_fields(&ranked, &ledger, None);
    let mut inner = json!({
        "request_hash": key,
        "algorithm": "registry-aware-v1",
        "corpus_version": "0.11.5",
        "timestamp": timestamp(),
    });
    if let (Some(dst), Some(src)) = (inner.as_object_mut(), fields_sel.as_object_mut()) {
        for (k, v) in src { dst.insert(k.clone(), v.clone()); }
    }
    inner["pattern_gap_report"] = gap;
    inner["matched_registry_routes"] = json!(matched);
    inner["ledger_snapshot"] = ledger;
    inner["brief"] = brief;
    inner["cache_hit"] = json!(false);
    if arg_flag(&args, "--gap-report-only") {
        println!("{}", safe_dump(&inner["pattern_gap_report"]).trim_end_matches('\n'));
        println!();
        return;
    }
    let mut receipt = json!({"retrieval_receipt": inner});
    let (cache_path, logged) = persist(&receipt, &cache_dir, "receipt-registry");
    receipt["retrieval_receipt"]["cached_to"] = json!(cache_path.to_string_lossy());
    receipt["retrieval_receipt"]["logged_to"] = json!(logged.to_string_lossy());
    let mut text = safe_dump(&receipt);
    text = alias_shared_routes(&text, &matched);
    println!("{}", text.trim_end_matches('\n'));
    println!();
    let status = receipt["retrieval_receipt"]["status"].as_str().unwrap_or("");
    std::process::exit(if status == "SELECTED" { 0 } else { 4 });
}

fn alias_shared_routes(text: &str, matched: &[String]) -> String {
    if matched.is_empty() {
        return text.to_string();
    }
    let mut block = String::from("matched_registry_routes:\n");
    for route in matched {
        block.push_str("    - ");
        block.push_str(route);
        block.push('\n');
    }
    let replacement = format!("matched_registry_routes: &id001\n    - {}\n", matched.join("\n    - "));
    let first = text.replacen(&block, &replacement, 1);
    let second_block = {
        let mut s = String::from("  matched_registry_routes:\n");
        for route in matched {
            s.push_str("  - ");
            s.push_str(route);
            s.push('\n');
        }
        s
    };
    first.replacen(&second_block, "  matched_registry_routes: *id001\n", 1)
}
