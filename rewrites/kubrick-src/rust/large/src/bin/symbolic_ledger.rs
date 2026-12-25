use kcommon::cli::{arg_option, arg_option_all, positionals};
use kcommon::jsonutil::{python_json_dumps, sha256_hex};
use kcommon::paths::write_text;
use kcommon::pyyaml::safe_dump;
use kcommon::timeutil::utc_timestamp;
use kcommon::yamlload::load_structured;
use serde_json::{json, Map, Value};
use std::env;
use std::path::{Path, PathBuf};

fn load(path: &Path) -> Value {
    if !path.exists() {
        return json!({});
    }
    load_structured(path).unwrap_or(json!({}))
}

fn dump(data: &Value, path: Option<&Path>) {
    let text = safe_dump(data);
    if let Some(p) = path {
        let _ = write_text(p, &text);
    } else {
        print!("{}", text);
    }
}

fn as_f64(v: Option<&Value>, default: f64) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(default),
        Some(Value::String(s)) => s.parse().unwrap_or(default),
        _ => default,
    }
}

fn init(project_id: &str) -> Value {
    json!({
        "schema_version": "1.0.0",
        "project_id": project_id,
        "governing_grammar": null,
        "supporting_grammars": [],
        "active_motifs": [],
        "retired_motifs": [],
        "prohibited_motifs": [],
        "unresolved_payoffs": [],
        "completed_payoffs": [],
        "collisions": [],
        "cultural_boundaries": [],
        "symbolic_debt": 0.0,
        "saturation_score": 0.0,
        "revision": 0,
        "updated_at": utc_timestamp(),
        "pattern_history": [],
        "evidence_log": [],
        "authority": {"state": "PROPOSED", "forge_canonical": false},
    })
}

fn audit(d: &Value) -> Value {
    let mut errors = Vec::new();
    if d.get("schema_version").and_then(|v| v.as_str()) != Some("1.0.0") {
        errors.push("unsupported schema_version");
    }
    if d.get("project_id").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        errors.push("project_id required");
    }
    let supporting = d.get("supporting_grammars").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    if supporting > 2 {
        errors.push("supporting_grammars exceeds 2");
    }
    let ids: Vec<String> = d.get("active_motifs").and_then(|v| v.as_array()).map(|arr| {
        arr.iter().filter_map(|m| m.get("motif_id").and_then(|v| v.as_str()).map(|s| s.to_string())).collect()
    }).unwrap_or_default();
    let mut uniq = ids.clone();
    uniq.sort();
    uniq.dedup();
    if ids.len() != uniq.len() {
        errors.push("duplicate active motif ids");
    }
    match d.get("saturation_score") {
        Some(v) if v.is_number() || v.as_str().and_then(|s| s.parse::<f64>().ok()).is_some() => {
            let sat = as_f64(d.get("saturation_score"), 0.0);
            if !(0.0..=1.0).contains(&sat) {
                errors.push("saturation_score outside 0..1");
            }
        }
        Some(_) => errors.push("saturation_score not numeric"),
        None => {
            let sat = 0.0;
            if !(0.0..=1.0).contains(&sat) {
                errors.push("saturation_score outside 0..1");
            }
        }
    }
    match d.get("symbolic_debt") {
        Some(v) if v.is_number() || v.as_str().and_then(|s| s.parse::<f64>().ok()).is_some() => {
            if as_f64(d.get("symbolic_debt"), 0.0) < 0.0 {
                errors.push("symbolic_debt below 0");
            }
        }
        Some(_) => errors.push("symbolic_debt not numeric"),
        None => {}
    }
    json!({
        "status": if errors.is_empty() { "VALID" } else { "INVALID" },
        "errors": errors,
        "active_motif_count": ids.len() as i64,
        "revision": d.get("revision").cloned().unwrap_or(json!(0)),
        "saturation_score": d.get("saturation_score").cloned().unwrap_or(json!(0)),
        "symbolic_debt": d.get("symbolic_debt").cloned().unwrap_or(json!(0)),
        "pattern_history_count": d.get("pattern_history").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0) as i64,
    })
}

fn recompute_saturation(d: &mut Value) {
    let motifs = d.get("active_motifs").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if motifs.is_empty() {
        d["saturation_score"] = json!(0.0);
        return;
    }
    let recurrences: i64 = motifs.iter().filter_map(|m| m.get("recurrence_count").and_then(|v| v.as_i64()).or(Some(0))).sum();
    let collisions = d.get("collisions").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    let unresolved = d.get("unresolved_payoffs").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
    let density = (motifs.len() as f64 * 0.12 + recurrences as f64 * 0.04 + collisions as f64 * 0.08 + unresolved as f64 * 0.05).min(1.0);
    d["saturation_score"] = json!(kcommon::jsonutil::python_round(density, 4));
    let debt = as_f64(d.get("symbolic_debt"), 0.0) + collisions as f64 * 0.05 + unresolved as f64 * 0.03;
    d["symbolic_debt"] = json!(kcommon::jsonutil::python_round(debt.max(0.0), 4));
}

fn append_evidence(d: &mut Value, kind: &str, detail: &str, refs: &[String]) {
    if d.get("evidence_log").is_none() {
        d["evidence_log"] = json!([]);
    }
    let rev = d.get("revision").cloned().unwrap_or(json!(0));
    d["evidence_log"].as_array_mut().unwrap().push(json!({
        "at": utc_timestamp(),
        "kind": kind,
        "detail": detail,
        "refs": refs,
        "revision": rev,
    }));
}

fn record_pattern_use(d: &mut Value, pattern_id: &str, source_project: Option<&str>, outcome_confidence: f64, evidence: &[String]) {
    if d.get("pattern_history").is_none() {
        d["pattern_history"] = json!([]);
    }
    let project = source_project
        .map(|s| s.to_string())
        .or_else(|| d.get("project_id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| "unknown".into());
    let history = d["pattern_history"].as_array_mut().unwrap();
    if let Some(existing) = history.iter_mut().find(|h| h.get("pattern_id").and_then(|v| v.as_str()) == Some(pattern_id)) {
        let use_count = existing.get("use_count").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
        existing["use_count"] = json!(use_count);
        let mut ev: Vec<String> = existing.get("evidence_of_use").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        ev.extend(evidence.iter().cloned());
        ev.sort();
        ev.dedup();
        existing["evidence_of_use"] = json!(ev);
        let mut projects: Vec<String> = existing.get("source_projects").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        projects.push(project);
        projects.sort();
        projects.dedup();
        existing["source_projects"] = json!(projects);
        let prev = as_f64(existing.get("outcome_confidence"), 0.5);
        existing["outcome_confidence"] = json!(kcommon::jsonutil::python_round(prev * 0.7 + outcome_confidence * 0.3, 4));
    } else {
        history.push(json!({
            "pattern_id": pattern_id,
            "evidence_of_use": evidence,
            "source_projects": [project],
            "outcome_confidence": outcome_confidence,
            "use_count": 1,
        }));
    }
}

fn mutate(d: &mut Value, motif_id: &str, observed_form: &str, state: &str, mutation: &str, ownership: Option<&str>, pattern_links: &[String], convergence_sites: &[String]) {
    if d.get("active_motifs").is_none() {
        d["active_motifs"] = json!([]);
    }
    let exists = d["active_motifs"].as_array().unwrap().iter().any(|m| m.get("motif_id").and_then(|v| v.as_str()) == Some(motif_id));
    let detail;
    if exists {
        let motifs = d["active_motifs"].as_array_mut().unwrap();
        let existing = motifs.iter_mut().find(|m| m.get("motif_id").and_then(|v| v.as_str()) == Some(motif_id)).unwrap();
        existing["current_state"] = json!(state);
        existing["last_mutation"] = json!(mutation);
        let rec = existing.get("recurrence_count").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
        existing["recurrence_count"] = json!(rec);
        if let Some(o) = ownership {
            existing["ownership"] = json!(o);
        }
        if !pattern_links.is_empty() {
            let mut links: Vec<String> = existing.get("pattern_links").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
            links.extend(pattern_links.iter().cloned());
            links.sort();
            links.dedup();
            existing["pattern_links"] = json!(links);
        }
        if !convergence_sites.is_empty() {
            let mut sites: Vec<String> = existing.get("convergence_sites").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
            sites.extend(convergence_sites.iter().cloned());
            sites.sort();
            sites.dedup();
            existing["convergence_sites"] = json!(sites);
        }
        detail = format!("mutated {} via {}", motif_id, mutation);
    } else {
        d["active_motifs"].as_array_mut().unwrap().push(json!({
            "motif_id": motif_id,
            "observed_form": observed_form,
            "current_state": state,
            "recurrence_count": 1,
            "last_mutation": mutation,
            "ownership": ownership,
            "pattern_links": pattern_links,
            "convergence_sites": convergence_sites,
        }));
        detail = format!("introduced {}", motif_id);
    }
    let rev = d.get("revision").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
    d["revision"] = json!(rev);
    d["updated_at"] = json!(utc_timestamp());
    recompute_saturation(d);
    append_evidence(d, "mutation", &detail, pattern_links);
    for link in pattern_links {
        let pid = d.get("project_id").and_then(|v| v.as_str()).map(|s| s.to_string());
        record_pattern_use(d, link, pid.as_deref(), 0.6, &[format!("ledger_mutation:{}", motif_id)]);
    }
}

fn export_for_retrieval(d: &Value) -> Value {
    let motifs: Vec<Value> = d.get("active_motifs").and_then(|v| v.as_array()).map(|arr| {
        arr.iter().filter(|m| m.is_object()).map(|m| json!({
            "motif_id": m.get("motif_id"),
            "observed_form": m.get("observed_form"),
            "current_state": m.get("current_state"),
            "recurrence_count": m.get("recurrence_count"),
            "pattern_links": m.get("pattern_links").cloned().unwrap_or(json!([])),
        })).collect()
    }).unwrap_or_default();
    let motif_ids: Vec<Value> = d.get("active_motifs").and_then(|v| v.as_array()).map(|arr| arr.iter().map(|m| m.get("motif_id").cloned().unwrap_or(Value::Null)).collect()).unwrap_or_default();
    let payload = json!({
        "project_id": d.get("project_id"),
        "motifs": motif_ids,
        "revision": d.get("revision").cloned().unwrap_or(json!(0)),
        "saturation": d.get("saturation_score").cloned().unwrap_or(json!(0)),
    });
    let hash = sha256_hex(kcommon::jsonutil::python_json_dumps(&payload, None, true, true).as_bytes());
    json!({
        "project_id": d.get("project_id"),
        "governing_grammar": d.get("governing_grammar"),
        "supporting_grammars": d.get("supporting_grammars").cloned().unwrap_or(json!([])),
        "active_motifs": motifs,
        "retired_motifs": d.get("retired_motifs").cloned().unwrap_or(json!([])),
        "prohibited_motifs": d.get("prohibited_motifs").cloned().unwrap_or(json!([])),
        "unresolved_payoffs": d.get("unresolved_payoffs").cloned().unwrap_or(json!([])),
        "completed_payoffs": d.get("completed_payoffs").cloned().unwrap_or(json!([])),
        "collisions": d.get("collisions").cloned().unwrap_or(json!([])),
        "cultural_boundaries": d.get("cultural_boundaries").cloned().unwrap_or(json!([])),
        "symbolic_debt": d.get("symbolic_debt").cloned().unwrap_or(json!(0)),
        "saturation_score": d.get("saturation_score").cloned().unwrap_or(json!(0)),
        "pattern_history": d.get("pattern_history").cloned().unwrap_or(json!([])),
        "revision": d.get("revision").cloned().unwrap_or(json!(0)),
        "snapshot_hash": &hash[..16],
    })
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let pos = positionals(&args);
    let cmd = pos.first().cloned().unwrap_or_default();
    if cmd == "init" {
        let project_id = arg_option(&args, "--project-id").expect("--project-id");
        let out = arg_option(&args, "--out").expect("--out");
        dump(&init(&project_id), Some(Path::new(&out)));
        return;
    }
    if cmd == "rehydrate" {
        let export = arg_option(&args, "--forge-export").expect("--forge-export");
        let out = arg_option(&args, "--out").expect("--out");
        let data = load(Path::new(&export));
        let project_id = arg_option(&args, "--project-id");
        let ledger = rehydrate(&data, project_id.as_deref());
        dump(&ledger, Some(Path::new(&out)));
        return;
    }
    let ledger_path = arg_option(&args, "--ledger").expect("--ledger");
    let path = PathBuf::from(&ledger_path);
    let mut data = load(&path);
    if cmd == "audit" {
        let report = audit(&data);
        println!("{}", python_json_dumps(&report, Some(2), false, true));
        std::process::exit(if report["status"] == "VALID" { 0 } else { 1 });
    }
    if cmd == "mutate" {
        mutate(
            &mut data,
            &arg_option(&args, "--motif-id").unwrap(),
            &arg_option(&args, "--observed-form").unwrap(),
            &arg_option(&args, "--state").unwrap(),
            &arg_option(&args, "--mutation").unwrap(),
            arg_option(&args, "--ownership").as_deref(),
            &arg_option_all(&args, "--pattern-link"),
            &arg_option_all(&args, "--convergence-site"),
        );
        let out = arg_option(&args, "--out").map(PathBuf::from).unwrap_or(path);
        dump(&data, Some(&out));
        return;
    }
    if cmd == "export-retrieval" {
        let snap = export_for_retrieval(&data);
        if let Some(out) = arg_option(&args, "--out") {
            dump(&snap, Some(Path::new(&out)));
        } else {
            println!("{}", safe_dump(&snap).trim_end_matches('\n'));
            println!();
        }
        return;
    }
    if cmd == "record-pattern" {
        let pattern_id = arg_option(&args, "--pattern-id").unwrap();
        let conf = arg_option(&args, "--outcome-confidence").and_then(|s| s.parse().ok()).unwrap_or(0.5);
        let mut evidence = arg_option_all(&args, "--evidence");
        if evidence.is_empty() {
            evidence.push("manual_record".into());
        }
        let pid = data.get("project_id").and_then(|v| v.as_str()).map(|s| s.to_string());
        record_pattern_use(&mut data, &pattern_id, pid.as_deref(), conf, &evidence);
        let rev = data.get("revision").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
        data["revision"] = json!(rev);
        data["updated_at"] = json!(utc_timestamp());
        let out = arg_option(&args, "--out").map(PathBuf::from).unwrap_or(path);
        dump(&data, Some(&out));
        return;
    }
    if cmd == "apply-forge" {
        let bundle = load(Path::new(&arg_option(&args, "--forge-bundle").unwrap()));
        apply_forge(&mut data, &bundle);
        let out = arg_option(&args, "--out").map(PathBuf::from).unwrap_or(path);
        dump(&data, Some(&out));
    }
}

fn rehydrate(export_data: &Value, project_id: Option<&str>) -> Value {
    if export_data.get("schema_version").and_then(|v| v.as_str()) == Some("1.0.0") && export_data.get("active_motifs").is_some() {
        let mut ledger = export_data.clone();
        if ledger.get("pattern_history").is_none() { ledger["pattern_history"] = json!([]); }
        if ledger.get("evidence_log").is_none() { ledger["evidence_log"] = json!([]); }
        if ledger.get("authority").is_none() { ledger["authority"] = json!({"state":"PROPOSED","forge_canonical": true}); }
        ledger["authority"]["forge_canonical"] = json!(true);
        ledger["updated_at"] = json!(utc_timestamp());
        return ledger;
    }
    let arch = export_data.get("symbolic_architecture").unwrap_or(export_data);
    let motifs = arch.get("motif_registry")
        .or_else(|| export_data.get("forge_mappings").and_then(|m| m.get("ledger_motifs")))
        .or_else(|| export_data.get("motifs"))
        .cloned()
        .unwrap_or(json!([]));
    let pid = project_id
        .map(|s| s.to_string())
        .or_else(|| export_data.get("project_id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .or_else(|| arch.get("project_id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| "forge-project".into());
    let mut ledger = init(&pid);
    ledger["authority"] = json!({"state":"PROPOSED","forge_canonical": true});
    if let Some(arr) = motifs.as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                mutate(&mut ledger, s, s, "present", "rehydrated_from_forge", None, &[], &[]);
                continue;
            }
            if !item.is_object() { continue; }
            let mid = item.get("motif_id").or_else(|| item.get("id")).and_then(|v| v.as_str()).unwrap_or("motif");
            let links: Vec<String> = item.get("pattern_links").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
            let sites: Vec<String> = item.get("convergence_sites").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
            mutate(
                &mut ledger,
                mid,
                item.get("observed_form").and_then(|v| v.as_str()).unwrap_or(mid),
                item.get("current_state").or_else(|| item.get("state")).and_then(|v| v.as_str()).unwrap_or("present"),
                item.get("last_mutation").and_then(|v| v.as_str()).unwrap_or("rehydrated_from_forge"),
                item.get("ownership").and_then(|v| v.as_str()),
                &links,
                &sites,
            );
        }
    }
    ledger
}

fn apply_forge(ledger: &mut Value, bundle: &Value) {
    let status = bundle.get("validation").and_then(|v| v.get("status")).and_then(|v| v.as_str());
    if status.is_some() && status != Some("VALID") {
        eprintln!("forge bundle is not VALID");
        std::process::exit(1);
    }
    let signals = bundle.get("signals").cloned().unwrap_or(json!({}));
    let delta = signals.get("ledger_delta").cloned().unwrap_or(json!({}));
    if let Some(arr) = delta.get("motifs_removed").and_then(|v| v.as_array()) {
        for mid in arr {
            let mid = mid.as_str().unwrap_or("");
            if let Some(active) = ledger.get("active_motifs").and_then(|v| v.as_array()) {
                let kept: Vec<Value> = active.iter().filter(|m| m.get("motif_id").and_then(|v| v.as_str()) != Some(mid)).cloned().collect();
                ledger["active_motifs"] = json!(kept);
            }
            let mut retired: Vec<String> = ledger.get("retired_motifs").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
            retired.push(mid.to_string());
            retired.sort();
            retired.dedup();
            ledger["retired_motifs"] = json!(retired);
        }
    }
    if let Some(arr) = delta.get("motifs_added").and_then(|v| v.as_array()) {
        for mid in arr {
            let mid = mid.as_str().unwrap_or("");
            let exists = ledger.get("active_motifs").and_then(|v| v.as_array()).map(|a| a.iter().any(|m| m.get("motif_id").and_then(|v| v.as_str()) == Some(mid))).unwrap_or(false);
            if !exists {
                mutate(ledger, mid, mid, "present", "forge_added", None, &[], &[]);
            }
        }
    }
    if let Some(arr) = delta.get("motifs_mutated").and_then(|v| v.as_array()) {
        for mid in arr {
            let mid_s = mid.as_str().unwrap_or("");
            let existing = ledger.get("active_motifs").and_then(|v| v.as_array()).and_then(|a| a.iter().find(|m| m.get("motif_id").and_then(|v| v.as_str()) == Some(mid_s)).cloned());
            if let Some(existing) = existing {
                let links: Vec<String> = existing.get("pattern_links").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
                mutate(
                    ledger,
                    mid_s,
                    existing.get("observed_form").and_then(|v| v.as_str()).unwrap_or(mid_s),
                    existing.get("current_state").and_then(|v| v.as_str()).unwrap_or("mutated"),
                    "forge_mutated",
                    existing.get("ownership").and_then(|v| v.as_str()),
                    &links,
                    &[],
                );
            }
        }
    }
    if let Some(sat) = signals.get("saturation") {
        if let Some(score) = sat.get("score") { ledger["saturation_score"] = json!(as_f64(Some(score), 0.0)); }
        if let Some(debt) = sat.get("debt") { ledger["symbolic_debt"] = json!(as_f64(Some(debt), 0.0)); }
    }
    if let Some(collisions) = signals.get("collisions") {
        if collisions.get("count").and_then(|v| v.as_i64()).unwrap_or(0) != 0 || collisions.get("count").and_then(|v| v.as_f64()).unwrap_or(0.0) != 0.0 {
            if let Some(ids) = collisions.get("pattern_ids").and_then(|v| v.as_array()) {
                if ledger.get("collisions").is_none() { ledger["collisions"] = json!([]); }
                for pid in ids {
                    ledger["collisions"].as_array_mut().unwrap().push(json!({"type":"REDUNDANT","patterns":[pid],"rationale":"imported from forge collision report"}));
                }
            }
        }
    }
    let rev = ledger.get("revision").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
    ledger["revision"] = json!(rev);
    ledger["updated_at"] = json!(utc_timestamp());
    if ledger.get("authority").is_none() { ledger["authority"] = json!({}); }
    ledger["authority"]["forge_canonical"] = json!(true);
    let bundle_id = bundle.get("bundle_id").and_then(|v| v.as_str()).unwrap_or("");
    append_evidence(ledger, "forge_bundle", &format!("applied forge bundle {}", bundle.get("bundle_id").cloned().unwrap_or(Value::Null)), &[bundle_id.to_string()]);
}
