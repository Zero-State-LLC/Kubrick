use kcommon::cli::{arg_flag, arg_option};
use kcommon::paths::kubrick_out_dir;
use kcommon::pyyaml::safe_dump;
use kcommon::retrieve::*;
use kcommon::yamlload::load_structured;
use serde_json::{json, Value};
use std::env;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let brief = read_brief(arg_option(&args, "--brief"));
    let ledger = ledger_snapshot(&brief);
    let key = cache_key(&brief, &ledger);
    let cache = kubrick_out_dir(&["retrieval", "cache"]).join(format!("{}.json", key));
    if !arg_flag(&args, "--no-cache") && cache.exists() {
        let mut receipt = load_structured(&cache).unwrap_or(json!({}));
        receipt["retrieval_receipt"]["cache_hit"] = json!(true);
        println!("{}", safe_dump(&receipt).trim_end_matches('\n'));
        println!();
        let status = receipt["retrieval_receipt"]["status"].as_str().unwrap_or("");
        std::process::exit(if status == "SELECTED" { 0 } else { 4 });
    }
    let mut ranked: Vec<Value> = load_all_patterns().iter().map(|p| score_pattern(p, &brief, &ledger)).collect();
    ranked.sort_by(|a, b| {
        let sa = a["total_score"].as_f64().unwrap_or(0.0);
        let sb = b["total_score"].as_f64().unwrap_or(0.0);
        sb.partial_cmp(&sa).unwrap().then(a["pattern_id"].as_str().cmp(&b["pattern_id"].as_str()))
    });
    let mut rejected = Vec::new();
    for item in &ranked {
        let reasons: Vec<String> = item.get("collisions").and_then(|v| v.as_array()).map(|a| {
            a.iter().filter_map(|c| c.get("type").and_then(|v| v.as_str()).filter(|t| ["PROHIBITED","CONTRADICTORY","CULTURALLY_INCOMPATIBLE","OWNERSHIP_CONFLICT","AUTHORITY_PROMOTION","PROVIDER_SEMANTIC_DROP"].contains(t)).map(|s| s.to_string())).collect()
        }).unwrap_or_default();
        if !reasons.is_empty() {
            rejected.push(json!({"pattern_id": item["pattern_id"], "reason": reasons.join(", ")}));
        }
    }
    let mut fields = selection_fields(&ranked, &ledger, Some(json!(rejected)));
    let mut receipt_inner = json!({
        "request_hash": key,
        "algorithm": "deterministic-v0.11",
        "timestamp": timestamp(),
    });
    if let (Some(dst), Some(src)) = (receipt_inner.as_object_mut(), fields.as_object_mut()) {
        for (k, v) in src { dst.insert(k.clone(), v.clone()); }
    }
    receipt_inner["pattern_gap_report"] = gap_report(&brief, &ranked);
    receipt_inner["ledger_snapshot"] = ledger;
    receipt_inner["brief"] = brief;
    receipt_inner["cache_hit"] = json!(false);
    if arg_flag(&args, "--gap-report-only") {
        println!("{}", safe_dump(&receipt_inner["pattern_gap_report"]).trim_end_matches('\n'));
        println!();
        return;
    }
    let mut receipt = json!({"retrieval_receipt": receipt_inner});
    let (cache_path, logged) = persist(&receipt, &kubrick_out_dir(&["retrieval", "cache"]), "receipt");
    receipt["retrieval_receipt"]["cached_to"] = json!(cache_path.to_string_lossy());
    receipt["retrieval_receipt"]["logged_to"] = json!(logged.to_string_lossy());
    println!("{}", safe_dump(&receipt).trim_end_matches('\n'));
    println!();
    let status = receipt["retrieval_receipt"]["status"].as_str().unwrap_or("");
    std::process::exit(if status == "SELECTED" { 0 } else { 4 });
}
