use kubrick_ports::cli::Args;
use kubrick_ports::io::{load_mapping, write_text};
use kubrick_ports::json;
use kubrick_ports::sha256;
use kubrick_ports::timeutil::utc_timestamp;
use kubrick_ports::value::Value;
use kubrick_ports::yaml;
use std::collections::BTreeSet;
use std::path::Path;

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        eprintln!("the following arguments are required: cmd");
        std::process::exit(2);
    }
    let cmd = argv[0].clone();
    let rest = &argv[1..];
    let args = Args::parse_from(rest, &[], &[]);
    let out = args.get("--output");
    let receipt = match cmd.as_str() {
        "saturation-score" => {
            let ledger = load_req(&args, "--ledger");
            score_saturation(&ledger)
        }
        "counterpoint" => {
            let packet = load_req(&args, "--packet");
            counterpoint(&packet)
        }
        "convergence-lock" => {
            let graph = load_req(&args, "--graph");
            lock_convergence(&graph, args.get("--site-id"))
        }
        "surface-occult-audit" => {
            let path = args.get("--input").unwrap_or("");
            let p = Path::new(path);
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
            if ["yaml", "yml", "json"].contains(&ext) {
                surface_occult_audit_value(&load_mapping(path).unwrap_or_else(|_| Value::object()))
            } else {
                surface_occult_audit_text(&std::fs::read_to_string(path).unwrap_or_default())
            }
        }
        "symbolic-architecture-export" => {
            let graph = load_req(&args, "--graph");
            let ledger = args.get("--ledger").map(|p| load_mapping(p).unwrap_or_else(|_| Value::object()));
            let brief = args.get("--brief").map(|p| load_mapping(p).unwrap_or_else(|_| Value::object()));
            export_symbolic_architecture(&graph, ledger.as_ref(), brief.as_ref())
        }
        "motif-mutation" => {
            let mut ledger = load_req(&args, "--ledger");
            let receipt = mutate_motif(
                &mut ledger,
                args.get_or("--motif-id", ""),
                args.get_or("--observed-form", ""),
                args.get_or("--state", ""),
                args.get_or("--mutation", ""),
            );
            if let Some(path) = args.get("--write-ledger") {
                if receipt.get("status").and_then(|v| v.as_str()) == Some("OK") {
                    dump(&ledger, Some(path));
                }
            }
            receipt
        }
        other => {
            eprintln!("unknown command {}", other);
            std::process::exit(1);
        }
    };
    dump(&receipt, out);
    let status = receipt.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if status == "NOT_COMPUTABLE" {
        std::process::exit(4);
    }
    std::process::exit(if ["OK", "PASS", "WARN"].contains(&status) {
        0
    } else {
        1
    });
}

fn load_req(args: &Args, flag: &str) -> Value {
    let Some(path) = args.get(flag) else {
        eprintln!("the following arguments are required: {}", flag);
        std::process::exit(2);
    };
    load_mapping(path).unwrap_or_else(|e| {
        eprintln!("{}", e);
        std::process::exit(1);
    })
}

fn dump(data: &Value, path: Option<&str>) {
    let text = yaml::dump(data);
    if let Some(path) = path {
        let _ = write_text(path, &text);
    }
    print!("{}", text);
    println!();
}

fn receipt_id(payload: &Value) -> String {
    sha256::sha256_hex(json::dumps_canonical(payload).as_bytes())[..16].to_string()
}

fn base_receipt(operator: &str, status: &str, errors: Vec<Value>, data: Value) -> Value {
    let mut body = Value::object();
    body.set("schema_version", Value::str("1.0.0"));
    body.set("operator", Value::str(operator));
    body.set("status", Value::str(status));
    body.set("timestamp", Value::str(utc_timestamp()));
    body.set("errors", Value::Array(errors));
    body.set("result", data);
    let mut auth = Value::object();
    auth.set(
        "state",
        Value::str(if status != "NOT_COMPUTABLE" {
            "OBSERVATION"
        } else {
            "NOT_COMPUTABLE"
        }),
    );
    auth.set("automatic_application_allowed", Value::Bool(false));
    auth.set("fail_closed", Value::Bool(true));
    body.set("authority", auth);
    let id = receipt_id(&body);
    body.set("receipt_id", Value::str(id));
    body
}

fn score_saturation(ledger: &Value) -> Value {
    let motifs = match ledger.get("active_motifs") {
        Some(Value::Array(a)) => a.clone(),
        None | Some(Value::Null) => Vec::new(),
        _ => {
            return base_receipt(
                "saturation-score",
                "NOT_COMPUTABLE",
                vec![Value::str("active_motifs missing")],
                Value::object(),
            )
        }
    };
    let recurrences: i64 = motifs
        .iter()
        .filter(|m| m.is_object())
        .map(|m| m.get("recurrence_count").and_then(|v| v.as_i64()).unwrap_or(0))
        .sum();
    let collisions = ledger
        .get("collisions")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let unresolved = ledger
        .get("unresolved_payoffs")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    let debt = ledger
        .get("symbolic_debt")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let score = 1.0f64.min(
        (motifs.len() as f64) * 0.12
            + (recurrences as f64) * 0.04
            + (collisions as f64) * 0.08
            + (unresolved as f64) * 0.05
            + debt * 0.1,
    );
    let band = if score < 0.35 {
        "low"
    } else if score < 0.65 {
        "moderate"
    } else {
        "high"
    };
    let mut result = Value::object();
    result.set("saturation_score", Value::Float((score * 10000.0).round() / 10000.0));
    result.set("band", Value::str(band));
    result.set("active_motifs", Value::Int(motifs.len() as i64));
    result.set("recurrence_total", Value::Int(recurrences));
    result.set("collision_count", Value::Int(collisions as i64));
    result.set("unresolved_payoffs", Value::Int(unresolved as i64));
    result.set("symbolic_debt", Value::Float(debt));
    result.set(
        "recommendation",
        Value::str(if band == "high" {
            "reduce recurrence density or retire low-payoff motifs"
        } else {
            "within operable range"
        }),
    );
    base_receipt("saturation-score", "OK", Vec::new(), result)
}

fn tokens(items: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for item in items {
        for t in item.replace(',', " ").split_whitespace() {
            if t.len() > 3 {
                out.insert(t.to_string());
            }
        }
    }
    out
}

fn channel_list(channels: &Value, key: &str) -> Vec<String> {
    channels
        .get(key)
        .and_then(|v| v.as_array())
        .map(|a| a.iter().map(|x| x.py_str().to_ascii_lowercase()).collect())
        .unwrap_or_default()
}

fn counterpoint(packet: &Value) -> Value {
    let channels = packet
        .get("channels")
        .or_else(|| packet.get("symbolic_channels"))
        .cloned()
        .unwrap_or_else(Value::object);
    let diegetic = channel_list(&channels, "diegetic");
    let dramaturgical = channel_list(&channels, "dramaturgical");
    let cinematic = channel_list(&channels, "cinematic");
    if diegetic.is_empty() && dramaturgical.is_empty() && cinematic.is_empty() {
        return base_receipt(
            "counterpoint",
            "NOT_COMPUTABLE",
            vec![Value::str("no channel evidence")],
            Value::object(),
        );
    }
    let a = tokens(&diegetic);
    let b = tokens(&dramaturgical);
    let c = tokens(&cinematic);
    let overlap_ab = a.intersection(&b).count();
    let overlap_ac = a.intersection(&c).count();
    let overlap_bc = b.intersection(&c).count();
    let union: BTreeSet<_> = a.union(&b).cloned().collect::<BTreeSet<_>>().union(&c).cloned().collect();
    let total = union.len().max(1) as f64;
    let redundancy = (overlap_ab + overlap_ac + overlap_bc) as f64 / total;
    let diversity = 0.0f64.max(1.0 - 1.0f64.min(redundancy));
    let status = if diversity >= 0.45 { "OK" } else { "WARN" };
    let mut sizes = Value::object();
    sizes.set("diegetic", Value::Int(diegetic.len() as i64));
    sizes.set("dramaturgical", Value::Int(dramaturgical.len() as i64));
    sizes.set("cinematic", Value::Int(cinematic.len() as i64));
    let mut result = Value::object();
    result.set(
        "counterpoint_score",
        Value::Float((diversity * 10000.0).round() / 10000.0),
    );
    result.set(
        "redundancy_ratio",
        Value::Float((1.0f64.min(redundancy) * 10000.0).round() / 10000.0),
    );
    result.set("channel_sizes", sizes);
    result.set(
        "recommendation",
        Value::str(if diversity < 0.45 {
            "introduce channel conflict or withheld confirmation"
        } else {
            "channels diversify adequately"
        }),
    );
    base_receipt("counterpoint", status, Vec::new(), result)
}

fn lock_convergence(graph: &Value, site_id: Option<&str>) -> Value {
    let sites = graph
        .get("convergence_sites")
        .and_then(|v| v.as_array())
        .map(|a| a.to_vec())
        .unwrap_or_default();
    if sites.is_empty() {
        return base_receipt(
            "convergence-lock",
            "NOT_COMPUTABLE",
            vec![Value::str("no convergence sites")],
            Value::object(),
        );
    }
    let (site, site_id) = if let Some(id) = site_id {
        match sites.iter().find(|s| s.get("site_id").and_then(|v| v.as_str()) == Some(id)) {
            Some(s) => (s.clone(), id.to_string()),
            None => {
                return base_receipt(
                    "convergence-lock",
                    "NOT_COMPUTABLE",
                    vec![Value::str(format!("unknown site_id {}", id))],
                    Value::object(),
                )
            }
        }
    } else {
        let site = sites
            .iter()
            .max_by(|a, b| {
                a.get("mask_priority")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
                    .partial_cmp(
                        &b.get("mask_priority")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0),
                    )
                    .unwrap()
            })
            .cloned()
            .unwrap();
        let id = site
            .get("site_id")
            .map(|v| v.py_str())
            .unwrap_or_default();
        (site, id)
    };
    let node_ids = site.get("node_ids").cloned().unwrap_or_else(Value::array);
    let edge_ids = site.get("edge_ids").cloned().unwrap_or_else(Value::array);
    let effect = site
        .get("observable_effect")
        .map(|v| v.py_str())
        .unwrap_or_default();
    let mut errors = Vec::new();
    if node_ids.as_array().map(|a| a.len()).unwrap_or(0) < 2 {
        errors.push(Value::str("site requires at least two nodes"));
    }
    if edge_ids.as_array().map(|a| a.is_empty()).unwrap_or(true)
        && site.get("functions").map(|v| !v.truthy()).unwrap_or(true)
    {
        errors.push(Value::str("site lacks edge or function evidence"));
    }
    if effect.trim().is_empty() {
        errors.push(Value::str("site lacks observable effect"));
    }
    if !errors.is_empty() {
        let mut data = Value::object();
        data.set("site_id", Value::str(&site_id));
        return base_receipt("convergence-lock", "NOT_COMPUTABLE", errors, data);
    }
    let mut result = Value::object();
    result.set("locked_site_id", Value::str(site_id));
    result.set("node_ids", node_ids);
    result.set("edge_ids", edge_ids);
    result.set("observable_effect", Value::str(effect));
    result.set(
        "mask_priority",
        site.get("mask_priority").cloned().unwrap_or(Value::Null),
    );
    result.set(
        "lock_policy",
        Value::str("preserve site identity across frames; mutate only declared participants"),
    );
    base_receipt("convergence-lock", "OK", Vec::new(), result)
}

const ESOTERICA: &[&str] = &[
    "nigredo",
    "albedo",
    "citrinitas",
    "rubedo",
    "syzygy",
    "ouroboros",
    "choronzon",
    "kabbalah",
    "qabalah",
    "sephirot",
    "ain soph",
    "magnum opus",
    "solve et coagula",
    "thelema",
    "egregore",
];

fn surface_occult_audit_text(text: &str) -> Value {
    let blob = text.to_ascii_lowercase();
    occult_from_blob(&blob)
}

fn surface_occult_audit_value(packet: &Value) -> Value {
    let surface = packet
        .get("surface_output")
        .or_else(|| packet.get("audience_prompt"))
        .cloned()
        .unwrap_or_else(|| packet.clone());
    let blob = if surface.is_object() {
        json::dumps_canonical(&surface).to_ascii_lowercase()
    } else if let Some(s) = surface.as_str() {
        s.to_ascii_lowercase()
    } else {
        json::dumps_canonical(packet).to_ascii_lowercase()
    };
    occult_from_blob(&blob)
}

fn occult_from_blob(blob: &str) -> Value {
    let mut hits: Vec<String> = ESOTERICA
        .iter()
        .filter(|t| blob.contains(*t))
        .map(|s| s.to_string())
        .collect();
    hits.sort();
    hits.dedup();
    let status = if hits.is_empty() { "PASS" } else { "FAIL" };
    let errors = if hits.is_empty() {
        Vec::new()
    } else {
        vec![Value::str(format!(
            "named esoterica in surface: {}",
            hits.join(", ")
        ))]
    };
    let mut result = Value::object();
    result.set(
        "named_esoterica_found",
        Value::Array(hits.iter().map(|s| Value::str(s)).collect()),
    );
    result.set("audience_safe", Value::Bool(hits.is_empty()));
    result.set(
        "repair",
        if hits.is_empty() {
            Value::Null
        } else {
            Value::str("replace named esoterica with observable geometry, material, rhythm, or relation")
        },
    );
    base_receipt("surface-occult-audit", status, errors, result)
}

fn export_symbolic_architecture(graph: &Value, ledger: Option<&Value>, brief: Option<&Value>) -> Value {
    let nodes = graph.get("nodes").and_then(|v| v.as_array()).map(|a| a.to_vec()).unwrap_or_default();
    if graph
        .get("validation")
        .and_then(|v| v.get("status"))
        .and_then(|v| v.as_str())
        .map(|s| s != "VALID")
        .unwrap_or(false)
        && nodes.is_empty()
    {
        return base_receipt(
            "symbolic-architecture-export",
            "NOT_COMPUTABLE",
            vec![Value::str("graph invalid or empty")],
            Value::object(),
        );
    }
    let mut motifs = Vec::new();
    for node in &nodes {
        if !node.is_object() {
            continue;
        }
        let mut m = Value::object();
        m.set(
            "motif_id",
            node.get("id")
                .or_else(|| node.get("motif_id"))
                .cloned()
                .unwrap_or(Value::Null),
        );
        m.set(
            "observed_form",
            node.get("observed_form").cloned().unwrap_or(Value::Null),
        );
        m.set(
            "initial_state",
            node.get("initial_state").cloned().unwrap_or(Value::Null),
        );
        m.set(
            "target_state",
            node.get("target_state").cloned().unwrap_or(Value::Null),
        );
        m.set(
            "pattern_links",
            node.get("pattern_links").cloned().unwrap_or_else(Value::array),
        );
        m.set(
            "provenance",
            node.get("provenance_label")
                .cloned()
                .unwrap_or(Value::str("OBSERVED")),
        );
        motifs.push(m);
    }
    if let Some(ledger) = ledger {
        if let Some(Value::Array(active)) = ledger.get("active_motifs") {
            for m in active {
                let id = m.get("motif_id");
                if motifs.iter().any(|x| x.get("motif_id") == id) {
                    continue;
                }
                let mut row = Value::object();
                row.set("motif_id", id.cloned().unwrap_or(Value::Null));
                row.set(
                    "observed_form",
                    m.get("observed_form").cloned().unwrap_or(Value::Null),
                );
                row.set(
                    "current_state",
                    m.get("current_state").cloned().unwrap_or(Value::Null),
                );
                row.set(
                    "pattern_links",
                    m.get("pattern_links").cloned().unwrap_or_else(Value::array),
                );
                row.set("provenance", Value::str("LEDGER"));
                motifs.push(row);
            }
        }
    }
    let surface = graph.get("surface_output").cloned().unwrap_or_else(Value::object);
    let mut encoding = Value::object();
    encoding.set(
        "geometry",
        surface.get("geometry").cloned().unwrap_or_else(Value::array),
    );
    encoding.set("light", surface.get("light").cloned().unwrap_or_else(Value::array));
    encoding.set(
        "material",
        surface.get("material").cloned().unwrap_or_else(Value::array),
    );
    encoding.set(
        "state_differentials",
        surface
            .get("state_differentials")
            .cloned()
            .unwrap_or_else(Value::array),
    );
    let mut architecture = Value::object();
    architecture.set(
        "governing_tension",
        brief
            .and_then(|b| b.get("dramatic_problem"))
            .cloned()
            .or_else(|| {
                graph
                    .get("symbolic_intent")
                    .and_then(|s| s.get("dramatic_function"))
                    .cloned()
            })
            .unwrap_or(Value::Null),
    );
    architecture.set(
        "symbolic_intent",
        graph.get("symbolic_intent").cloned().unwrap_or_else(Value::object),
    );
    architecture.set("motif_registry", Value::Array(motifs.clone()));
    architecture.set(
        "relations",
        graph.get("edges").cloned().unwrap_or_else(Value::array),
    );
    architecture.set(
        "convergence_plan",
        graph
            .get("convergence_sites")
            .cloned()
            .unwrap_or_else(Value::array),
    );
    architecture.set(
        "residue_plan",
        graph
            .get("residue")
            .or_else(|| surface.get("residue"))
            .cloned()
            .unwrap_or_else(Value::array),
    );
    architecture.set("cinematic_encoding", encoding.clone());
    architecture.set(
        "tradition_boundaries",
        ledger
            .and_then(|l| l.get("cultural_boundaries"))
            .or_else(|| brief.and_then(|b| b.get("cultural_boundaries")))
            .cloned()
            .unwrap_or_else(Value::array),
    );
    let occult = surface_occult_audit_value(&encoding);
    if occult
        .get("result")
        .and_then(|r| r.get("named_esoterica_found"))
        .map(|v| v.truthy())
        .unwrap_or(false)
    {
        let mut data = Value::object();
        data.set("partial_architecture", architecture);
        return base_receipt(
            "symbolic-architecture-export",
            "NOT_COMPUTABLE",
            occult
                .get("errors")
                .and_then(|v| v.as_array())
                .map(|a| a.to_vec())
                .unwrap_or_default(),
            data,
        );
    }
    let ids: Vec<Value> = motifs
        .iter()
        .filter_map(|m| m.get("motif_id").cloned())
        .filter(|v| v.truthy())
        .collect();
    let mut forge = Value::object();
    forge.set("ledger_motifs", Value::Array(ids.clone()));
    let mut shots = Value::object();
    shots.set(
        "geometry",
        encoding.get("geometry").cloned().unwrap_or_else(Value::array),
    );
    shots.set("recurrence", Value::Array(ids));
    forge.set("shot_contracts", shots);
    let mut prov = Value::object();
    prov.set(
        "graph_id",
        graph.get("graph_id").cloned().unwrap_or(Value::Null),
    );
    prov.set(
        "project_id",
        ledger
            .and_then(|l| l.get("project_id"))
            .or_else(|| brief.and_then(|b| b.get("project_id")))
            .cloned()
            .unwrap_or(Value::Null),
    );
    prov.set("motif_count", Value::Int(motifs.len() as i64));
    let mut history = Vec::new();
    if let Some(ledger) = ledger {
        if let Some(Value::Array(active)) = ledger.get("active_motifs") {
            for m in active {
                if m.is_object() {
                    let mut row = Value::object();
                    row.set(
                        "motif_id",
                        m.get("motif_id").cloned().unwrap_or(Value::Null),
                    );
                    row.set(
                        "last_mutation",
                        m.get("last_mutation").cloned().unwrap_or(Value::Null),
                    );
                    row.set(
                        "recurrence_count",
                        m.get("recurrence_count").cloned().unwrap_or(Value::Null),
                    );
                    history.push(row);
                }
            }
        }
    }
    let mut auth = Value::object();
    auth.set("state", Value::str("PROPOSED"));
    auth.set("forge_canonical", Value::Bool(false));
    auth.set("automatic_application_allowed", Value::Bool(false));
    let mut export = Value::object();
    export.set("symbolic_architecture", architecture);
    export.set("forge_mappings", forge);
    export.set("provenance_summary", prov);
    export.set("mutation_history", Value::Array(history));
    export.set("authority", auth);
    base_receipt("symbolic-architecture-export", "OK", Vec::new(), export)
}

fn mutate_motif(ledger: &mut Value, motif_id: &str, observed_form: &str, state: &str, mutation: &str) -> Value {
    if !ledger.has("active_motifs") {
        ledger.set("active_motifs", Value::array());
    }
    let existing_idx = ledger
        .get("active_motifs")
        .and_then(|v| v.as_array())
        .and_then(|a| {
            a.iter()
                .position(|m| m.get("motif_id").and_then(|v| v.as_str()) == Some(motif_id))
        });
    let (before, after) = if let Some(idx) = existing_idx {
        let before = ledger
            .get("active_motifs")
            .and_then(|v| v.as_array())
            .map(|a| a[idx].clone())
            .unwrap();
        if let Some(arr) = ledger.get_mut("active_motifs").and_then(|v| v.as_array_mut()) {
            arr[idx].set("current_state", Value::str(state));
            arr[idx].set("last_mutation", Value::str(mutation));
            let count = arr[idx]
                .get("recurrence_count")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                + 1;
            arr[idx].set("recurrence_count", Value::Int(count));
        }
        let after = ledger
            .get("active_motifs")
            .and_then(|v| v.as_array())
            .map(|a| a[idx].clone())
            .unwrap();
        (before, after)
    } else {
        if observed_form.is_empty() {
            return base_receipt(
                "motif-mutation",
                "NOT_COMPUTABLE",
                vec![Value::str("observed_form required for new motif")],
                Value::object(),
            );
        }
        let mut after = Value::object();
        after.set("motif_id", Value::str(motif_id));
        after.set("observed_form", Value::str(observed_form));
        after.set("current_state", Value::str(state));
        after.set("recurrence_count", Value::Int(1));
        after.set("last_mutation", Value::str(mutation));
        after.set("ownership", Value::Null);
        after.set("pattern_links", Value::array());
        after.set("convergence_sites", Value::array());
        if let Some(arr) = ledger.get_mut("active_motifs").and_then(|v| v.as_array_mut()) {
            arr.push(after.clone());
        }
        (Value::Null, after)
    };
    let rev = ledger.get("revision").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
    ledger.set("revision", Value::Int(rev));
    let mut result = Value::object();
    result.set("motif_id", Value::str(motif_id));
    result.set("before", before);
    result.set("after", after);
    result.set("revision", Value::Int(rev));
    result.set(
        "note",
        Value::str("local ledger mutation is PROPOSED until Forge or human promotion"),
    );
    base_receipt("motif-mutation", "OK", Vec::new(), result)
}
