use kcommon::cli::arg_option;
use kcommon::jsonutil::python_json_dumps;
use kcommon::paths::write_text;
use kcommon::pyyaml::safe_dump;
use kcommon::yamlload::load_structured;
use serde_json::{json, Value};
use std::env;
use std::path::Path;

fn load(path: &str) -> Value { load_structured(Path::new(path)).unwrap_or(json!({})) }

fn negatives(packet: &Value) -> Vec<Value> {
    packet.get("shared_constraints").and_then(|s| s.get("negative_constraints")).and_then(|v| v.as_array()).cloned().unwrap_or_default()
}

fn base_frame(packet: &Value, frame: &Value) -> Value {
    json!({
        "frame_id": frame.get("frame_id"),
        "prompt": frame.get("prompt").and_then(|v| v.as_str()).unwrap_or(""),
        "continuity_lock": frame.get("continuity_from_previous").cloned().unwrap_or(json!([])),
        "state_constraints": frame.get("state_constraints").cloned().unwrap_or(json!([])),
        "negative_constraints": negatives(packet),
        "source_graph_id": packet.get("source_graph_id"),
    })
}

fn declared_aspect(packet: &Value, frame: &Value) -> String {
    if let Some(params) = frame.get("provider_parameters").and_then(|v| v.as_object()) {
        for key in ["aspect_ratio", "aspectRatio"] {
            if let Some(v) = params.get(key).and_then(|x| x.as_str()) {
                if !v.trim().is_empty() { return v.trim().to_string(); }
            }
        }
    }
    if let Some(shared) = packet.get("shared_constraints").and_then(|v| v.as_object()) {
        for key in ["aspect_ratio", "aspectRatio"] {
            if let Some(v) = shared.get(key).and_then(|x| x.as_str()) {
                if !v.trim().is_empty() { return v.trim().to_string(); }
            }
        }
    }
    "16:9".into()
}

fn adapt_one(packet: &Value, frame: &Value, provider: &str) -> Value {
    let mut base = base_frame(packet, frame);
    match provider {
        "flux" => {
            let joined = negatives(packet).iter().map(|t| t.as_str().unwrap_or("").to_string()).collect::<Vec<_>>().join(", ");
            base["negative_prompt"] = json!(joined);
            let params = frame.get("provider_parameters").cloned().unwrap_or(json!({}));
            base["generation_parameters"] = json!({
                "width": params.get("width").cloned().unwrap_or(json!(1280)),
                "height": params.get("height").cloned().unwrap_or(json!(720)),
                "guidance": params.get("guidance").cloned().unwrap_or(json!(3.5)),
                "steps": params.get("steps").cloned().unwrap_or(json!(28)),
                "identity_lock": true,
                "variation_policy": "mutate only declared frame deltas",
            });
        }
        "sd3" => {
            let subject = frame.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
            let mut composition_parts = Vec::new();
            if let Some(arr) = packet.get("shared_constraints").and_then(|s| s.get("visual_identity")).and_then(|v| v.as_array()) {
                for item in arr { composition_parts.push(item.as_str().unwrap_or("").to_string()); }
            }
            if let Some(arr) = frame.get("continuity_from_previous").and_then(|v| v.as_array()) {
                for item in arr { composition_parts.push(item.as_str().unwrap_or("").to_string()); }
            }
            let composition = composition_parts.join("; ");
            base["prompt"] = json!(if composition.is_empty() { format!("subject: {}", subject) } else { format!("subject: {}; composition: {}", subject, composition) });
            let joined = negatives(packet).iter().map(|t| t.as_str().unwrap_or("").to_string()).collect::<Vec<_>>().join(", ");
            base["negative_prompt"] = json!(joined);
            let params = frame.get("provider_parameters").cloned().unwrap_or(json!({}));
            base["generation_parameters"] = json!({
                "aspect_ratio": params.get("aspect_ratio").cloned().unwrap_or(json!("16:9")),
                "cfg_scale": params.get("cfg_scale").cloned().unwrap_or(json!(4.5)),
                "steps": params.get("steps").cloned().unwrap_or(json!(30)),
                "identity_lock": true,
                "seed_policy": "stable across storyboard unless operator overrides",
            });
        }
        "midjourney" => {
            let body = frame.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
            let params = frame.get("provider_parameters").cloned().unwrap_or(json!({}));
            let ar = params.get("aspect_ratio").and_then(|v| v.as_str()).unwrap_or("16:9");
            let stylize = params.get("stylize").cloned().unwrap_or(json!(50));
            let chaos = params.get("chaos").cloned().unwrap_or(json!(0));
            let no_terms = negatives(packet).iter().map(|t| format!("--no {}", t.as_str().unwrap_or(""))).collect::<Vec<_>>().join(" ");
            base["prompt"] = json!(format!("{} --ar {} --stylize {} --chaos {} --style raw {}", body, ar, stylize, chaos, no_terms).trim().to_string());
            base["generation_parameters"] = json!({
                "aspect_ratio": ar, "stylize": stylize, "chaos": chaos, "style": "raw",
                "identity_lock": true, "variation_policy": "vary only declared frame state",
            });
        }
        _ => {
            let params = frame.get("provider_parameters").cloned().unwrap_or(json!({}));
            base["generation_parameters"] = json!({
                "aspect_ratio": declared_aspect(packet, frame),
                "style_strength": params.get("style_strength").cloned().unwrap_or(json!("restrained")),
                "variation_policy": "preserve identity; vary only declared frame state",
            });
        }
    }
    base
}

fn preservation(packet: &Value, result: &Value) -> Value {
    let source = packet.get("frames").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let rendered = result.get("frames").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let same = source.len() == rendered.len() && !source.is_empty();
    let ids_match = source.iter().zip(rendered.iter()).all(|(a, b)| a.get("frame_id") == b.get("frame_id"));
    let identity = packet.get("source_graph_id").is_some() && result.get("source_graph_id") == packet.get("source_graph_id") && same && ids_match;
    let rendered_text = |r: &Value| python_json_dumps(r, None, false, false);
    let objects = same && source.iter().zip(rendered.iter()).all(|(s, r)| rendered_text(r).contains(s.get("prompt").and_then(|v| v.as_str()).unwrap_or("")));
    let marker = |m: &str| same && source.iter().zip(rendered.iter()).all(|(s, r)| {
        s.get("prompt").and_then(|v| v.as_str()).unwrap_or("").split("; ").filter(|p| p.contains(m)).all(|p| rendered_text(r).contains(p))
    });
    let visual = packet.get("shared_constraints").and_then(|s| s.get("visual_identity")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let geometry = same && rendered.iter().all(|r| visual.iter().all(|v| rendered_text(r).contains(v.as_str().unwrap_or(""))));
    let state_ok = same && source.iter().zip(rendered.iter()).all(|(s, r)| r.get("state_constraints") == Some(&s.get("state_constraints").cloned().unwrap_or(json!([]))) && s.get("state_constraints").and_then(|v| v.as_array()).map(|a| a.iter().all(|x| rendered_text(r).contains(x.as_str().unwrap_or("")))).unwrap_or(true));
    let cont_ok = same && source.iter().zip(rendered.iter()).all(|(s, r)| r.get("continuity_lock") == Some(&s.get("continuity_from_previous").cloned().unwrap_or(json!([]))));
    let negative = negatives(packet);
    let neg_ok = same && rendered.iter().all(|r| r.get("negative_constraints") == Some(&json!(negative.clone())));
    let checks = [
        ("identity_preserved", identity),
        ("required_objects_preserved", objects),
        ("ownership_preserved", marker("motif ownership")),
        ("geometry_preserved", geometry),
        ("state_change_preserved", state_ok),
        ("residue_preserved", marker("residue persists:")),
        ("continuity_preserved", cont_ok),
        ("negative_constraints_preserved", neg_ok),
    ];
    let mut report = json!({"schema_version": "1.0.0", "provider": result.get("provider")});
    let mut losses = Vec::new();
    for (name, ok) in checks {
        report[name] = json!(ok);
        if !ok { losses.push(name.trim_end_matches("_preserved").to_uppercase()); }
    }
    report["critical_invariants_preserved"] = json!(losses.is_empty());
    report["losses"] = json!(losses);
    report
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let packet = load(&arg_option(&args, "--packet").expect("--packet"));
    let provider = arg_option(&args, "--provider").expect("--provider");
    let mut errors: Vec<String> = packet.get("validation").and_then(|v| v.get("errors")).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    if packet.get("validation").and_then(|v| v.get("status")).and_then(|v| v.as_str()) != Some("VALID") {
        errors.push("neutral adapter packet is not VALID".into());
    }
    if packet.get("source_graph_id").map(|v| v.is_null() || v.as_str() == Some("")).unwrap_or(true) {
        errors.push("source_graph_id missing".into());
    }
    let mut frames = Vec::new();
    if let Some(arr) = packet.get("frames").and_then(|v| v.as_array()) {
        for frame in arr {
            frames.push(adapt_one(&packet, frame, &provider));
        }
    }
    let mut result = json!({
        "adapter": format!("{}-v1", provider),
        "provider": provider,
        "source_adapter_id": packet.get("adapter_id"),
        "source_graph_id": packet.get("source_graph_id"),
        "frames": frames,
        "shared_latent_graph": {
            "source_graph_id": packet.get("source_graph_id"),
            "mode": packet.get("mode"),
            "continuity_rules": packet.get("shared_constraints").and_then(|s| s.get("continuity_rules")).cloned().unwrap_or(json!([])),
            "prohibited_resets": packet.get("shared_constraints").and_then(|s| s.get("prohibited_resets")).cloned().unwrap_or(json!([])),
        },
        "private_state_policy": packet.get("private_state_policy"),
        "intent_policy": {"canonical_symbolic_intent_mutable": false, "syntax_only": true, "named_esoterica_allowed": false},
        "validation": {"status": if errors.is_empty() && !frames.is_empty() { "VALID" } else { "INVALID" }, "errors": if errors.is_empty() && frames.is_empty() { json!(["no frames available"]) } else { json!(errors) }},
    });
    let report = preservation(&packet, &result);
    result["preservation_report"] = report.clone();
    if report["critical_invariants_preserved"] != true {
        let mut errs: Vec<String> = result["validation"]["errors"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        if let Some(losses) = report["losses"].as_array() {
            for loss in losses { errs.push(format!("PROVIDER_LOSS:{}", loss.as_str().unwrap_or(""))); }
        }
        errs.sort(); errs.dedup();
        result["validation"] = json!({"status":"INVALID","errors": errs});
    }
    if let Some(w) = packet.get("prep_warnings") { result["prep_warnings"] = w.clone(); }
    result["spend_estimate"] = json!({"label":"INFERRED","status":"NOT_COMPUTABLE","unit":null,"resolution":null,"rate":null,"shots":[],"total_credits":null});
    result["execution_checklist"] = json!(["on -32602 or 'Job not found', check get_movie includeCredits before any retry", "wait on processingJobId, not generationJobIds"]);
    let text = safe_dump(&result);
    if let Some(out) = arg_option(&args, "--output") {
        let _ = write_text(Path::new(&out), &text);
    } else {
        println!("{}", text.trim_end_matches('\n'));
        println!();
    }
    std::process::exit(if result["validation"]["status"] == "VALID" { 0 } else { 1 });
}
