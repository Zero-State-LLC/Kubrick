use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_structured, write_text};
use kubrick_ports::json;
use kubrick_ports::sha256;
use kubrick_ports::value::Value;
use kubrick_ports::yaml;
use std::collections::BTreeSet;
use std::path::Path;

fn main() {
    let args = Args::parse(&[], &["--input"]);
    let Some(project_id) = args.get("--project-id") else {
        eprintln!("the following arguments are required: --project-id");
        std::process::exit(2);
    };
    let inputs = args.all("--input");
    if inputs.is_empty() {
        eprintln!("the following arguments are required: --input");
        std::process::exit(2);
    }
    let paths: Vec<String> = inputs;
    let bundle = build_bundle(
        project_id,
        &paths,
        args.get("--forge-document-key"),
        args.get("--forge-state-hash"),
    );
    let text = yaml::dump(&bundle);
    if let Some(output) = args.get("--output") {
        let _ = write_text(output, &text);
    }
    print!("{}", text);
    println!();
    std::process::exit(
        if bundle
            .get("validation")
            .and_then(|v| v.get("status"))
            .and_then(|v| v.as_str())
            == Some("VALID")
        {
            0
        } else {
            1
        },
    );
}

fn load(path: &str) -> Value {
    if !Path::new(path).exists() {
        eprintln!("missing input: {}", path);
        std::process::exit(1);
    }
    load_structured(path).unwrap_or_else(|e| {
        eprintln!("{}", e);
        std::process::exit(1);
    })
}

fn as_list(v: Option<&Value>) -> Vec<Value> {
    match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(other) => vec![other.clone()],
    }
}

fn motif_ids(items: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    for item in as_list(items) {
        if item.is_object() {
            if let Some(mid) = item
                .get("motif_id")
                .or_else(|| item.get("id"))
                .or_else(|| item.get("pattern_id"))
            {
                if mid.truthy() {
                    out.push(mid.py_str());
                }
            }
        } else if !item.is_null() {
            out.push(item.py_str());
        }
    }
    out
}

fn detect_kind(paths: &[String], payloads: &[Value]) -> String {
    let mut kinds = BTreeSet::new();
    for (path, data) in paths.iter().zip(payloads) {
        let name = Path::new(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let nested = data
            .get("symbolic_revision_diff")
            .or_else(|| data.get("revision"))
            .cloned()
            .unwrap_or(Value::object());
        if name.contains("ledger") || data.has("before") || data.has("after") || data.has("ledger_diff")
        {
            kinds.insert("ledger_diff");
        }
        if name.contains("revision") || data.has("symbolic_revision_diff") || nested.truthy() {
            kinds.insert("revision_record");
        }
        if name.contains("saturation") || data.has("saturation_score") || data.has("saturation") {
            kinds.insert("saturation_report");
        }
        if name.contains("collision") || data.has("collisions") {
            kinds.insert("collision_report");
        }
        if name.contains("ingest")
            || data.has("ingestion")
            || matches!(
                data.get("status").and_then(|v| v.as_str()),
                Some("COMMITTED" | "REJECTED" | "PARTIAL")
            )
        {
            kinds.insert("ingestion_receipt");
        }
        if name.contains("payoff")
            || data.has("completed_payoffs")
            || data.has("unresolved_payoffs")
            || data.has("payoff")
        {
            kinds.insert("payoff_record");
        }
    }
    if kinds.is_empty() {
        return "mixed".into();
    }
    if kinds.len() == 1 {
        return kinds.iter().next().unwrap().to_string();
    }
    "mixed".into()
}

fn extract_ledger_delta(payloads: &[Value]) -> Value {
    let mut before = None;
    let mut after = None;
    for data in payloads {
        if data.has("before") && data.has("after") {
            before = data.get("before").cloned();
            after = data.get("after").cloned();
            break;
        }
        if let Some(diff) = data.get("ledger_diff") {
            if diff.is_object() {
                let mut o = Value::object();
                o.set("motifs_added", strs(motif_ids(diff.get("motifs_added"))));
                o.set("motifs_removed", strs(motif_ids(diff.get("motifs_removed"))));
                o.set("motifs_mutated", strs(motif_ids(diff.get("motifs_mutated"))));
                o.set(
                    "debt_delta",
                    diff.get("debt_delta").cloned().unwrap_or(Value::Null),
                );
                o.set(
                    "saturation_delta",
                    diff.get("saturation_delta").cloned().unwrap_or(Value::Null),
                );
                o.set(
                    "revision_span",
                    diff.get("revision_span").cloned().unwrap_or(Value::Null),
                );
                return o;
            }
        }
    }
    if before.as_ref().map(|v| v.is_object()) != Some(true)
        || after.as_ref().map(|v| v.is_object()) != Some(true)
    {
        for data in payloads {
            if data.has("active_motifs")
                || (data.get("schema_version").and_then(|v| v.as_str()) == Some("1.0.0")
                    && data.has("project_id"))
            {
                after = Some(data.clone());
                break;
            }
        }
        let Some(after) = after.filter(|v| v.is_object()) else {
            let mut o = Value::object();
            o.set("motifs_added", Value::array());
            o.set("motifs_removed", Value::array());
            o.set("motifs_mutated", Value::array());
            o.set("debt_delta", Value::Null);
            o.set("saturation_delta", Value::Null);
            o.set("revision_span", Value::Null);
            return o;
        };
        let mut o = Value::object();
        o.set("motifs_added", strs(motif_ids(after.get("active_motifs"))));
        o.set("motifs_removed", Value::array());
        o.set("motifs_mutated", Value::array());
        o.set("debt_delta", Value::Null);
        o.set("saturation_delta", Value::Null);
        o.set(
            "revision_span",
            after.get("revision").cloned().unwrap_or(Value::Null),
        );
        return o;
    }
    let before = before.unwrap();
    let after = after.unwrap();
    let before_ids: BTreeSet<String> = motif_ids(before.get("active_motifs")).into_iter().collect();
    let after_ids: BTreeSet<String> = motif_ids(after.get("active_motifs")).into_iter().collect();
    let before_states = motif_states(&before);
    let after_states = motif_states(&after);
    let mut mutated: Vec<String> = before_ids
        .intersection(&after_ids)
        .filter(|mid| before_states.get(*mid) != after_states.get(*mid))
        .cloned()
        .collect();
    mutated.sort();
    let debt_b = num(before.get("symbolic_debt"));
    let debt_a = num(after.get("symbolic_debt"));
    let sat_b = num(before.get("saturation_score"));
    let sat_a = num(after.get("saturation_score"));
    let rev_b = before.get("revision").and_then(|v| v.as_i64()).unwrap_or(0);
    let rev_a = after.get("revision").and_then(|v| v.as_i64()).unwrap_or(0);
    let mut o = Value::object();
    o.set(
        "motifs_added",
        strs(after_ids.difference(&before_ids).cloned().collect()),
    );
    o.set(
        "motifs_removed",
        strs(before_ids.difference(&after_ids).cloned().collect()),
    );
    o.set("motifs_mutated", strs(mutated));
    o.set("debt_delta", Value::Float(round4(debt_a - debt_b)));
    o.set("saturation_delta", Value::Float(round4(sat_a - sat_b)));
    o.set("revision_span", Value::Int((rev_a - rev_b).max(0)));
    o
}

fn motif_states(doc: &Value) -> std::collections::BTreeMap<String, String> {
    let mut m = std::collections::BTreeMap::new();
    for item in as_list(doc.get("active_motifs")) {
        if let Some(id) = item.get("motif_id").and_then(|v| v.as_str()) {
            m.insert(
                id.to_string(),
                format!(
                    "{:?}|{:?}|{:?}",
                    item.get("current_state"),
                    item.get("last_mutation"),
                    item.get("recurrence_count")
                ),
            );
        }
    }
    m
}

fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Int(n)) => *n as f64,
        Some(Value::Float(n)) => *n,
        Some(Value::Str(s)) => s.parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn round4(n: f64) -> f64 {
    (n * 10000.0).round() / 10000.0
}

fn strs(items: Vec<String>) -> Value {
    Value::Array(items.into_iter().map(Value::Str).collect())
}

fn extract_revision(payloads: &[Value]) -> Value {
    let fields = [
        "preserved",
        "removed",
        "weakened",
        "strengthened",
        "orphaned_setups",
        "broken_payoffs",
        "required_repairs",
    ];
    let mut out = Value::object();
    for f in fields {
        out.set(f, Value::array());
    }
    for data in payloads {
        let rev = data
            .get("symbolic_revision_diff")
            .or_else(|| data.get("revision"))
            .cloned()
            .unwrap_or_else(|| data.clone());
        if !rev.is_object() {
            continue;
        }
        for field in fields {
            for item in as_list(rev.get(field)) {
                let text = if item.is_object() {
                    item.get("motif_id")
                        .or_else(|| item.get("note"))
                        .map(|v| v.py_str())
                        .unwrap_or_else(|| json::dumps_canonical(&item))
                } else {
                    item.py_str()
                };
                if text.is_empty() {
                    continue;
                }
                if let Some(arr) = out.get_mut(field).and_then(|v| v.as_array_mut()) {
                    if !arr.iter().any(|x| x.as_str() == Some(text.as_str())) {
                        arr.push(Value::str(text));
                    }
                }
            }
        }
    }
    out
}

fn extract_saturation(payloads: &[Value]) -> Value {
    let mut score: Option<f64> = None;
    let mut debt: Option<f64> = None;
    let mut trend = "unknown".to_string();
    let mut deltas = Vec::new();
    for data in payloads {
        if let Some(sat) = data.get("saturation") {
            if sat.is_object() {
                if sat.get("score").map(|v| !v.is_null()).unwrap_or(false) {
                    score = Some(num(sat.get("score")));
                }
                if sat.get("debt").map(|v| !v.is_null()).unwrap_or(false) {
                    debt = Some(num(sat.get("debt")));
                }
                if let Some(t) = sat.get("trend").and_then(|v| v.as_str()) {
                    if ["rising", "falling", "stable", "unknown"].contains(&t) {
                        trend = t.to_string();
                    }
                }
            }
        }
        if data.get("saturation_score").map(|v| !v.is_null()).unwrap_or(false) {
            score = Some(num(data.get("saturation_score")));
        }
        if data.get("symbolic_debt").map(|v| !v.is_null()).unwrap_or(false) {
            debt = Some(num(data.get("symbolic_debt")));
        }
        if data.get("saturation_delta").map(|v| !v.is_null()).unwrap_or(false) {
            deltas.push(num(data.get("saturation_delta")));
        }
        if let Some(after) = data.get("after") {
            if after.is_object() && after.get("saturation_score").map(|v| !v.is_null()).unwrap_or(false)
            {
                score = Some(num(after.get("saturation_score")));
                debt = Some(num(after.get("symbolic_debt").or_else(|| {
                    debt.map(|_| after.get("symbolic_debt").unwrap_or(&Value::Float(0.0)))
                })));
                if after.get("symbolic_debt").is_none() {
                    debt = Some(debt.unwrap_or(0.0));
                }
                if let Some(before) = data.get("before") {
                    if before.is_object()
                        && before
                            .get("saturation_score")
                            .map(|v| !v.is_null())
                            .unwrap_or(false)
                    {
                        deltas.push(score.unwrap() - num(before.get("saturation_score")));
                    }
                }
            }
        }
    }
    if !deltas.is_empty() {
        let mean = deltas.iter().sum::<f64>() / deltas.len() as f64;
        trend = if mean > 0.02 {
            "rising".into()
        } else if mean < -0.02 {
            "falling".into()
        } else {
            "stable".into()
        };
    }
    let mut o = Value::object();
    o.set("score", score.map(Value::Float).unwrap_or(Value::Null));
    o.set("trend", Value::str(trend));
    o.set("debt", debt.map(Value::Float).unwrap_or(Value::Null));
    o
}

fn extract_collisions(payloads: &[Value]) -> Value {
    let mut types = BTreeSet::new();
    let mut pattern_ids = BTreeSet::new();
    let mut count = 0;
    for data in payloads {
        let mut collisions = data.get("collisions").cloned();
        if collisions.is_none() {
            collisions = data.get("after").and_then(|a| a.get("collisions")).cloned();
        }
        for item in as_list(collisions.as_ref()) {
            count += 1;
            if item.is_object() {
                if let Some(t) = item.get("type") {
                    if t.truthy() {
                        types.insert(t.py_str());
                    }
                }
                for x in as_list(item.get("patterns")) {
                    pattern_ids.insert(x.py_str());
                }
            } else {
                types.insert(item.py_str());
            }
        }
    }
    let mut o = Value::object();
    o.set("count", Value::Int(count));
    o.set("types", strs(types.into_iter().collect()));
    o.set("pattern_ids", strs(pattern_ids.into_iter().collect()));
    o
}

fn extract_ingestion(payloads: &[Value]) -> Value {
    let mut status = Value::Null;
    let mut motif_ok = Value::Null;
    let mut mutation_ok = Value::Null;
    let mut notes = Vec::new();
    for data in payloads {
        let ing = data
            .get("ingestion")
            .filter(|v| v.is_object())
            .cloned()
            .unwrap_or_else(|| data.clone());
        if let Some(cand) = ing.get("status").and_then(|v| v.as_str()) {
            if ["COMMITTED", "REJECTED", "PARTIAL", "UNKNOWN"].contains(&cand) {
                status = Value::str(cand);
            }
        }
        if ing.has("motif_identity_preserved") {
            motif_ok = Value::Bool(ing.get("motif_identity_preserved").unwrap().truthy());
        }
        if ing.has("mutation_history_preserved") {
            mutation_ok = Value::Bool(ing.get("mutation_history_preserved").unwrap().truthy());
        }
        for note in as_list(ing.get("notes")) {
            notes.push(Value::str(note.py_str()));
        }
        if data.get("committed").and_then(|v| v.as_bool()) == Some(true) {
            status = Value::str("COMMITTED");
        }
        if data.get("rejected").and_then(|v| v.as_bool()) == Some(true) {
            status = Value::str("REJECTED");
        }
    }
    let mut o = Value::object();
    o.set("status", status);
    o.set("motif_identity_preserved", motif_ok);
    o.set("mutation_history_preserved", mutation_ok);
    o.set("notes", Value::Array(notes));
    o
}

fn payoff_item(item: &Value) -> String {
    if item.is_object() {
        item.get("id")
            .or_else(|| item.get("payoff"))
            .map(|v| v.py_str())
            .unwrap_or_else(|| item.py_str())
    } else {
        item.py_str()
    }
}

fn extract_payoff(payloads: &[Value]) -> Value {
    let mut realized = BTreeSet::new();
    let mut unresolved = BTreeSet::new();
    let mut failed = BTreeSet::new();
    for data in payloads {
        let sources = [
            data.clone(),
            data.get("after")
                .filter(|v| v.is_object())
                .cloned()
                .unwrap_or_else(Value::object),
            data.get("payoff")
                .filter(|v| v.is_object())
                .cloned()
                .unwrap_or_else(Value::object),
        ];
        for src in sources {
            for item in as_list(src.get("completed_payoffs").or_else(|| src.get("realized"))) {
                realized.insert(payoff_item(&item));
            }
            for item in as_list(src.get("unresolved_payoffs").or_else(|| src.get("unresolved"))) {
                unresolved.insert(payoff_item(&item));
            }
            for item in as_list(
                src.get("failed_payoffs")
                    .or_else(|| src.get("failed"))
                    .or_else(|| src.get("broken_payoffs")),
            ) {
                failed.insert(payoff_item(&item));
            }
        }
    }
    let mut o = Value::object();
    o.set("realized", strs(realized.into_iter().collect()));
    o.set("unresolved", strs(unresolved.into_iter().collect()));
    o.set("failed", strs(failed.into_iter().collect()));
    o
}

fn build_pattern_evidence(
    payloads: &[Value],
    project_id: &str,
    collisions: &Value,
    payoff: &Value,
    ledger_delta: &Value,
) -> Value {
    let mut by_pattern: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    let ensure = |map: &mut std::collections::BTreeMap<String, Value>, pid: &str| {
        map.entry(pid.to_string()).or_insert_with(|| {
            let mut rec = Value::object();
            rec.set("pattern_id", Value::str(pid));
            rec.set("evidence_of_use", Value::array());
            rec.set("source_projects", Value::Array(vec![Value::str(project_id)]));
            rec.set("outcome_confidence", Value::Float(0.5));
            rec.set("debt_contribution", Value::Float(0.0));
            rec.set("collision_count", Value::Int(0));
            rec.set("payoff_status", Value::str("unknown"));
            rec
        });
    };
    for data in payloads {
        for pid in as_list(
            data.get("pattern_ids")
                .or_else(|| data.get("selected_patterns")),
        ) {
            let id = if pid.is_object() {
                pid.get("pattern_id")
                    .or_else(|| pid.get("primary"))
                    .map(|v| v.py_str())
                    .unwrap_or_default()
            } else {
                pid.py_str()
            };
            if id.is_empty() {
                continue;
            }
            ensure(&mut by_pattern, &id);
            push_ev(by_pattern.get_mut(&id).unwrap(), "explicit_pattern_reference");
        }
        let motifs = if data.has("active_motifs") {
            data.get("active_motifs")
        } else {
            data.get("after").and_then(|a| a.get("active_motifs"))
        };
        for motif in as_list(motifs) {
            if !motif.is_object() {
                continue;
            }
            for link in as_list(motif.get("pattern_links")) {
                let id = link.py_str();
                ensure(&mut by_pattern, &id);
                let rec = by_pattern.get_mut(&id).unwrap();
                push_ev(
                    rec,
                    &format!(
                        "motif:{}",
                        motif
                            .get("motif_id")
                            .map(|v| v.py_str())
                            .unwrap_or_else(|| "unknown".into())
                    ),
                );
                let mid = motif.get("motif_id").map(|v| v.py_str()).unwrap_or_default();
                if list_has(ledger_delta.get("motifs_mutated"), &mid) {
                    push_ev(rec, "mutation_observed");
                    let conf = rec
                        .get("outcome_confidence")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.5)
                        .max(0.7);
                    rec.set("outcome_confidence", Value::Float(conf));
                }
                if list_has(ledger_delta.get("motifs_removed"), &mid) {
                    push_ev(rec, "motif_removed");
                    let conf = rec
                        .get("outcome_confidence")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.5)
                        .min(0.35);
                    rec.set("outcome_confidence", Value::Float(conf));
                }
            }
        }
    }
    for pid in as_list(collisions.get("pattern_ids")) {
        let id = pid.py_str();
        ensure(&mut by_pattern, &id);
        let rec = by_pattern.get_mut(&id).unwrap();
        let count = rec.get("collision_count").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
        rec.set("collision_count", Value::Int(count));
        push_ev(rec, "collision_detected");
        rec.set("outcome_confidence", Value::Float(0.4));
        let debt = rec
            .get("debt_contribution")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            + 0.1;
        rec.set("debt_contribution", Value::Float(round4(debt)));
    }
    let failed = as_list(payoff.get("failed"));
    let realized = as_list(payoff.get("realized"));
    let unresolved = as_list(payoff.get("unresolved"));
    if !failed.is_empty() {
        for rec in by_pattern.values_mut() {
            rec.set("payoff_status", Value::str("failed"));
            push_ev(rec, "payoff_failed");
            rec.set("outcome_confidence", Value::Float(0.3));
            let debt = rec
                .get("debt_contribution")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0)
                + 0.15;
            rec.set("debt_contribution", Value::Float(round4(debt)));
        }
    } else if !realized.is_empty() && unresolved.is_empty() {
        for rec in by_pattern.values_mut() {
            rec.set("payoff_status", Value::str("realized"));
            push_ev(rec, "payoff_realized");
            rec.set("outcome_confidence", Value::Float(0.8));
        }
    } else if !unresolved.is_empty() {
        for rec in by_pattern.values_mut() {
            if rec.get("payoff_status").and_then(|v| v.as_str()) == Some("unknown") {
                rec.set("payoff_status", Value::str("unresolved"));
                push_ev(rec, "payoff_unresolved");
            }
        }
    }
    let mut results = Vec::new();
    for rec in by_pattern.values_mut() {
        let mut ev: BTreeSet<String> = as_list(rec.get("evidence_of_use"))
            .into_iter()
            .map(|v| v.py_str())
            .collect();
        if ev.is_empty() {
            ev.insert("forge_observation".into());
        }
        rec.set("evidence_of_use", strs(ev.into_iter().collect()));
        results.push(rec.clone());
    }
    Value::Array(results)
}

fn push_ev(rec: &mut Value, text: &str) {
    if let Some(arr) = rec.get_mut("evidence_of_use").and_then(|v| v.as_array_mut()) {
        arr.push(Value::str(text));
    }
}

fn list_has(v: Option<&Value>, item: &str) -> bool {
    as_list(v).iter().any(|x| x.py_str() == item)
}

fn build_bundle(
    project_id: &str,
    paths: &[String],
    forge_document_key: Option<&str>,
    forge_state_hash: Option<&str>,
) -> Value {
    let payloads: Vec<Value> = paths.iter().map(|p| load(p)).collect();
    let kind = detect_kind(paths, &payloads);
    let ledger_delta = extract_ledger_delta(&payloads);
    let revision = extract_revision(&payloads);
    let saturation = extract_saturation(&payloads);
    let collisions = extract_collisions(&payloads);
    let ingestion = extract_ingestion(&payloads);
    let payoff = extract_payoff(&payloads);
    let pattern_evidence =
        build_pattern_evidence(&payloads, project_id, &collisions, &payoff, &ledger_delta);
    let mut errors = Vec::new();
    if paths.is_empty() {
        errors.push(Value::str("no source paths"));
    }
    if let Some(score) = saturation.get("score").and_then(|v| v.as_f64()) {
        if !(0.0..=1.0).contains(&score) {
            errors.push(Value::str("saturation score out of range"));
        }
    }
    let mut source = Value::object();
    source.set("kind", Value::str(kind));
    source.set(
        "paths",
        Value::Array(paths.iter().map(|p| Value::str(p)).collect()),
    );
    source.set(
        "forge_document_key",
        forge_document_key
            .map(Value::str)
            .unwrap_or(Value::Null),
    );
    source.set(
        "forge_state_hash",
        forge_state_hash.map(Value::str).unwrap_or(Value::Null),
    );
    let mut signals = Value::object();
    signals.set("ledger_delta", ledger_delta);
    signals.set("revision", revision);
    signals.set("saturation", saturation);
    signals.set("collisions", collisions);
    signals.set("ingestion", ingestion);
    signals.set("payoff", payoff);
    let mut authority = Value::object();
    authority.set("state", Value::str("OBSERVATION"));
    authority.set("forge_canonical", Value::Bool(true));
    authority.set("automatic_corpus_change_allowed", Value::Bool(false));
    let mut validation = Value::object();
    validation.set(
        "status",
        Value::str(if errors.is_empty() { "VALID" } else { "INVALID" }),
    );
    validation.set("errors", Value::Array(errors));
    let mut core = Value::object();
    core.set("schema_version", Value::str("1.0.0"));
    core.set("project_id", Value::str(project_id));
    core.set("source", source);
    core.set("signals", signals);
    core.set("pattern_evidence", pattern_evidence);
    core.set("authority", authority);
    core.set("validation", validation);
    let digest = sha256::sha256_hex(json::dumps_canonical(&core).as_bytes());
    core.set("bundle_id", Value::str(&digest[..16]));
    core
}
