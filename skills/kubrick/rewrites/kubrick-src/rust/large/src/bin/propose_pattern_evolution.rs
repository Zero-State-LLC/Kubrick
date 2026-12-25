use kcommon::cli::{arg_option, arg_option_all};
use kcommon::jsonutil::{python_json_dumps, python_round, sha256_hex};
use kcommon::paths::write_text;
use kcommon::pyyaml::safe_dump;
use kcommon::yamlload::load_mapping_path;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};

fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() { None } else { Some(python_round(values.iter().sum::<f64>() / values.len() as f64, 4)) }
}

fn receipt_matches(receipt: &Value, pattern_id: &str) -> bool {
    let selected = receipt.get("selected_patterns").cloned().unwrap_or(json!({}));
    if selected.get("primary").and_then(|v| v.as_str()) == Some(pattern_id) { return true; }
    selected.get("supporting").and_then(|v| v.as_array()).map(|a| a.iter().any(|x| x.as_str() == Some(pattern_id))).unwrap_or(false)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("usage: propose_pattern_evolution.py [-h] --pattern-id PATTERN_ID\n                                    [--receipt RECEIPT]\n                                    [--forge-bundle FORGE_BUNDLE] --output\n                                    OUTPUT [--receipt-output RECEIPT_OUTPUT]\n\noptions:\n  -h, --help            show this help message and exit\n  --pattern-id PATTERN_ID\n  --receipt RECEIPT     pattern-use receipt path\n  --forge-bundle FORGE_BUNDLE\n                        forge signal bundle path\n  --output OUTPUT       proposal YAML path\n  --receipt-output RECEIPT_OUTPUT\n                        optional multi-signal evolution receipt path\n");
        return;
    }
    let pattern_id = arg_option(&args, "--pattern-id").expect("--pattern-id");
    let receipts_p = arg_option_all(&args, "--receipt");
    let bundles_p = arg_option_all(&args, "--forge-bundle");
    let output = arg_option(&args, "--output").expect("--output");
    if receipts_p.is_empty() && bundles_p.is_empty() {
        eprintln!("provide at least one --receipt or --forge-bundle");
        std::process::exit(1);
    }
    let receipts: Vec<Value> = receipts_p.iter().map(|p| load_mapping_path(Path::new(p)).unwrap_or(json!({}))).collect();
    let bundles: Vec<Value> = bundles_p.iter().map(|p| load_mapping_path(Path::new(p)).unwrap_or(json!({}))).collect();
    let matching: Vec<&Value> = receipts.iter().filter(|r| receipt_matches(r, &pattern_id)).collect();
    let mut forge_hits: Vec<(&Value, &Value)> = Vec::new();
    for bundle in &bundles {
        if let Some(arr) = bundle.get("pattern_evidence").and_then(|v| v.as_array()) {
            if let Some(hit) = arr.iter().find(|item| item.get("pattern_id").and_then(|v| v.as_str()) == Some(pattern_id.as_str())) {
                forge_hits.push((bundle, hit));
            }
        }
    }
    if matching.is_empty() && forge_hits.is_empty() {
        eprintln!("no supplied receipt or forge bundle references the requested pattern");
        std::process::exit(1);
    }
    let accepted = matching.iter().filter(|r| r.get("outcome").and_then(|o| o.get("status")).and_then(|v| v.as_str()) == Some("ACCEPTED")).count();
    let rejected = matching.iter().filter(|r| r.get("outcome").and_then(|o| o.get("status")).and_then(|v| v.as_str()) == Some("REJECTED")).count();
    let partial = matching.iter().filter(|r| r.get("outcome").and_then(|o| o.get("status")).and_then(|v| v.as_str()) == Some("PARTIAL")).count();
    let nums = |key: &str| -> Vec<f64> {
        matching.iter().filter_map(|r| r.get("signals").and_then(|s| s.get(key)).and_then(|v| v.as_f64()).or_else(|| r.get("signals").and_then(|s| s.get(key)).and_then(|v| v.as_i64()).map(|i| i as f64))).collect()
    };
    let fidelity = nums("visual_fidelity");
    let feasibility = nums("production_feasibility");
    let anti: Vec<f64> = matching.iter().filter(|r| r.get("signals").and_then(|s| s.get("anti_slop_pass")).is_some()).map(|r| if r["signals"]["anti_slop_pass"].as_bool() == Some(true) { 1.0 } else { 0.0 }).collect();
    let cultural: Vec<f64> = matching.iter().filter(|r| r.get("signals").and_then(|s| s.get("cultural_boundary_respected")).map(|v| !v.is_null()).unwrap_or(false)).map(|r| if r["signals"]["cultural_boundary_respected"].as_bool() == Some(true) { 1.0 } else { 0.0 }).collect();
    let payoff: Vec<f64> = matching.iter().filter(|r| r.get("signals").and_then(|s| s.get("payoff_realized")).map(|v| !v.is_null()).unwrap_or(false)).map(|r| if r["signals"]["payoff_realized"].as_bool() == Some(true) { 1.0 } else { 0.0 }).collect();
    let graph: Vec<f64> = matching.iter().filter(|r| r.get("signals").and_then(|s| s.get("graph_valid")).is_some()).map(|r| if r["signals"]["graph_valid"].as_bool() == Some(true) { 1.0 } else { 0.0 }).collect();
    let mut conf_vals = nums("retrieval_confidence");
    let mut mutation_events = 0;
    let mut mutation_successes = 0;
    let mut collision_count = 0i64;
    let mut debt_total = 0.0;
    let mut failed_payoffs = 0;
    let mut source_projects: Vec<String> = Vec::new();
    for receipt in &matching {
        if let Some(p) = receipt.get("project_id").and_then(|v| v.as_str()) { source_projects.push(p.to_string()); }
        else if receipt.get("project_id").is_some() { source_projects.push(receipt["project_id"].to_string()); }
    }
    for (bundle, hit) in &forge_hits {
        source_projects.push(bundle.get("project_id").and_then(|v| v.as_str()).unwrap_or("unknown").to_string());
        conf_vals.push(hit.get("outcome_confidence").and_then(|v| v.as_f64()).unwrap_or(0.5));
        collision_count += hit.get("collision_count").and_then(|v| v.as_i64()).unwrap_or(0);
        debt_total += hit.get("debt_contribution").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if hit.get("payoff_status").and_then(|v| v.as_str()) == Some("failed") { failed_payoffs += 1; }
        let evidence = hit.get("evidence_of_use").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        if evidence.iter().any(|e| e.as_str().unwrap_or(&e.to_string()).contains("mutation") || e.to_string().contains("mutation")) {
            mutation_events += 1;
            if hit.get("outcome_confidence").and_then(|v| v.as_f64()).unwrap_or(0.0) >= 0.6 { mutation_successes += 1; }
        }
        let delta = bundle.get("signals").and_then(|s| s.get("ledger_delta")).cloned().unwrap_or(json!({}));
        if delta.get("motifs_mutated").and_then(|v| v.as_array()).map(|a| a.iter().any(|x| x.as_str() == Some(pattern_id.as_str()))).unwrap_or(false) {
            mutation_events += 1;
            mutation_successes += 1;
        }
    }
    let avg_fidelity = mean(&fidelity);
    let avg_feasibility = mean(&feasibility);
    let avg_anti = mean(&anti);
    let avg_cultural = mean(&cultural);
    let avg_payoff = mean(&payoff);
    let avg_graph = mean(&graph);
    let avg_conf = match mean(&conf_vals) {
        Some(v) if v != 0.0 => v,
        _ => 0.5,
    };
    let mutation_success = if mutation_events > 0 { Some(python_round(mutation_successes as f64 / mutation_events as f64, 4)) } else { None };
    let collision_pressure = if !matching.is_empty() || !forge_hits.is_empty() { Some((collision_count as f64 * 0.25).min(1.0)) } else { None };
    let debt_pressure = if !matching.is_empty() || !forge_hits.is_empty() { Some(debt_total.min(1.0)) } else { None };
    let mut delta: f64 = 0.0;
    let mut rationale: Vec<String> = Vec::new();
    let mut lifecycle = "NONE".to_string();
    let mut misuse: Vec<String> = Vec::new();
    let mut mutations: Vec<String> = Vec::new();
    if accepted >= 2 && rejected == 0 && (avg_fidelity.is_none() || avg_fidelity.unwrap() >= 0.9) {
        delta += 0.03; rationale.push("Repeated accepted outcomes with no observed rejection.".into());
    }
    if rejected >= 2 { delta -= 0.05; rationale.push("Repeated rejected outcomes require confidence reduction and human review.".into()); }
    if rejected >= 3 || failed_payoffs >= 2 {
        lifecycle = "DEPRECATE".into();
        rationale.push("Repeated debt, collision, or failed payoff evidence justifies deprecation proposal.".into());
        misuse.push("pattern repeatedly fails payoff realization or operator acceptance".into());
    }
    if collision_count >= 3 || debt_pressure.map(|d| d >= 0.45).unwrap_or(false) {
        if lifecycle == "NONE" { lifecycle = "DEPRECATE".into(); }
        rationale.push("Repeated collisions or symbolic debt pressure justify lifecycle review.".into());
        misuse.push("pattern contributes to ledger collisions or symbolic debt".into());
    }
    if collision_count >= 5 || (debt_pressure.map(|d| d >= 0.75).unwrap_or(false) && rejected >= 2) {
        lifecycle = "RETIRE".into();
        rationale.push("Severe repeated debt and failure evidence justify retirement proposal.".into());
    }
    if avg_fidelity.map(|v| v < 0.7).unwrap_or(false) { delta = delta.min(-0.03); rationale.push("Observed visual fidelity remains below 0.70.".into()); }
    if avg_feasibility.map(|v| v < 0.5).unwrap_or(false) { delta = delta.min(-0.03); rationale.push("Production feasibility remains below 0.50.".into()); misuse.push("production cost exceeds practical affordance for repeated use".into()); }
    if avg_anti.map(|v| v < 1.0).unwrap_or(false) { delta = delta.min(-0.02); rationale.push("Anti-slop compliance failed on at least one observed use.".into()); misuse.push("anti-slop gate failure observed in production use".into()); }
    if avg_cultural.map(|v| v < 1.0).unwrap_or(false) { delta = delta.min(-0.04); rationale.push("Cultural boundary was not respected in at least one observed use.".into()); misuse.push("cultural boundary violation risk".into()); }
    if avg_payoff.map(|v| v < 0.5).unwrap_or(false) { delta = delta.min(-0.03); rationale.push("Payoff realization rate is below 0.50.".into()); }
    if avg_payoff.map(|v| v >= 0.8).unwrap_or(false) && accepted >= 1 { delta += 0.02; rationale.push("Payoff realization is consistently observed.".into()); }
    if mutation_success.map(|v| v >= 0.75).unwrap_or(false) && mutation_events >= 2 { delta += 0.02; rationale.push("Mutation success is consistently observed under production pressure.".into()); mutations.push("production-pressure mutation path".into()); }
    if mutation_success.map(|v| v < 0.4).unwrap_or(false) && mutation_events >= 2 { delta = delta.min(-0.03); rationale.push("Mutation attempts repeatedly fail under production pressure.".into()); mutations.push("failed mutation under production pressure".into()); }
    if partial > 0 && accepted == 0 && rejected == 0 { rationale.push("Only partial outcomes observed; retain confidence pending stronger evidence.".into()); }
    if rationale.is_empty() { rationale.push("Evidence is mixed or insufficient; retain current confidence pending review.".into()); }
    delta = python_round(delta.max(-0.2).min(0.2), 4);
    let structural = !misuse.is_empty() || !mutations.is_empty() || lifecycle != "NONE";
    let large_conf = delta.abs() >= 0.08;
    let review_required = structural || large_conf || rejected >= 2;
    let mut review_reasons = Vec::new();
    if large_conf { review_reasons.push(format!("confidence_delta {} exceeds large-change threshold 0.08", delta)); }
    if structural { review_reasons.push("structural mutation or lifecycle change proposed".into()); }
    if rejected >= 2 { review_reasons.push("multiple rejected outcomes".into()); }
    if review_reasons.is_empty() { review_reasons.push("proposal retained for human acknowledgment".into()); }
    let mut misuse_sorted: Vec<String> = misuse.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
    let mut mutations_sorted: Vec<String> = mutations.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
    misuse_sorted.sort(); mutations_sorted.sort();
    let mut projects: Vec<String> = source_projects.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
    projects.sort();
    let use_receipts: Vec<Value> = matching.iter().map(|r| r.get("receipt_id").cloned().unwrap_or(json!("unknown"))).collect();
    let forge_ids: Vec<Value> = forge_hits.iter().map(|(b, _)| b.get("bundle_id").cloned().unwrap_or(json!("unknown"))).collect();
    let mut evolution = json!({
        "schema_version": "1.0.0",
        "pattern_id": pattern_id,
        "evidence_sources": {"use_receipts": use_receipts, "forge_bundles": forge_ids, "source_projects": projects},
        "multi_signal_scores": {
            "confidence_evidence": avg_conf,
            "mutation_success": mutation_success,
            "production_feasibility": avg_feasibility,
            "anti_slop_compliance": avg_anti,
            "cultural_boundary_respect": avg_cultural,
            "payoff_realization": avg_payoff,
            "collision_pressure": collision_pressure,
            "debt_pressure": debt_pressure,
        },
        "proposed_changes": {
            "confidence_delta": delta,
            "lifecycle_action": lifecycle,
            "structural": {"add_misuse_risks": misuse_sorted, "add_mutation_variables": mutations_sorted, "requires_human_approval": true},
        },
        "human_review_gate": {
            "required": review_required,
            "reasons": review_reasons,
            "automatic_application_allowed": false,
            "large_confidence_change": large_conf,
            "structural_mutation": structural,
        },
        "rationale": rationale,
        "authority": {"state": "PROPOSAL", "forge_canonical": true, "automatic_corpus_change_allowed": false},
    });
    let receipt_id = &sha256_hex(python_json_dumps(&evolution, None, true, true).as_bytes())[..16];
    evolution["receipt_id"] = json!(receipt_id);
    let mut history_ev: BTreeSet<String> = BTreeSet::new();
    for r in &matching {
        history_ev.insert(format!("use_receipt:{}", r.get("receipt_id").and_then(|v| v.as_str()).unwrap_or("unknown")));
    }
    for (_, hit) in &forge_hits {
        if let Some(arr) = hit.get("evidence_of_use").and_then(|v| v.as_array()) {
            for e in arr { history_ev.insert(e.as_str().unwrap_or("").to_string()); }
        }
    }
    let evidence_receipts = if evolution["evidence_sources"]["use_receipts"].as_array().map(|a| !a.is_empty()).unwrap_or(false) {
        evolution["evidence_sources"]["use_receipts"].clone()
    } else {
        evolution["evidence_sources"]["forge_bundles"].clone()
    };
    let mut proposal = json!({
        "schema_version": "1.0.0",
        "pattern_id": evolution["pattern_id"],
        "evidence_receipts": evidence_receipts,
        "proposed_changes": {
            "confidence_delta": delta,
            "add_misuse_risks": evolution["proposed_changes"]["structural"]["add_misuse_risks"],
            "add_mutation_variables": evolution["proposed_changes"]["structural"]["add_mutation_variables"],
            "lifecycle_action": lifecycle,
        },
        "rationale": evolution["rationale"],
        "review": {"status": "PROPOSED", "reviewer": null, "automatic_application_allowed": false},
        "multi_signal_receipt_id": receipt_id,
        "human_review_gate": evolution["human_review_gate"],
        "pattern_history": {
            "evidence_of_use": history_ev.into_iter().collect::<Vec<_>>(),
            "source_projects": evolution["evidence_sources"]["source_projects"],
            "outcome_confidence": avg_conf,
        },
    });
    let proposal_id = &sha256_hex(python_json_dumps(&proposal, None, true, true).as_bytes())[..16];
    proposal["proposal_id"] = json!(proposal_id);
    let out = PathBuf::from(&output);
    let _ = write_text(&out, &safe_dump(&proposal));
    let receipt_path = arg_option(&args, "--receipt-output").map(PathBuf::from).unwrap_or_else(|| {
        let stem = out.file_stem().unwrap().to_string_lossy();
        out.with_file_name(format!("{}.multi-signal.yaml", stem))
    });
    let _ = write_text(&receipt_path, &safe_dump(&evolution));
    println!("{}", safe_dump(&proposal).trim_end_matches('\n'));
    println!();
    println!("{}", safe_dump(&json!({"multi_signal_receipt_path": receipt_path.to_string_lossy()})).trim_end_matches('\n'));
    println!();
}
