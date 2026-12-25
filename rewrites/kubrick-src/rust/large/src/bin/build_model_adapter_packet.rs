use kcommon::cli::arg_option;
use kcommon::paths::write_text;
use kcommon::pyyaml::safe_dump;
use kcommon::yamlload::load_structured;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::env;
use std::path::Path;

fn load(path: &str) -> Value {
    load_structured(Path::new(path)).unwrap_or(json!({}))
}

fn prompted_parameters(frame: &Value) -> Value {
    let mut params = serde_json::Map::new();
    if let Some(raw) = frame.get("provider_parameters").and_then(|v| v.as_object()) {
        for (k, v) in raw { params.insert(k.clone(), v.clone()); }
    }
    for key in ["duration_seconds", "title", "scene", "sound", "speech_lines"] {
        if let Some(v) = frame.get(key) {
            if !v.is_null() && v.as_str() != Some("") {
                params.entry(key.to_string()).or_insert(v.clone());
            }
        }
    }
    for key in ["light_states", "object_states", "join", "opens_with", "prop_states", "characters", "wardrobe", "apply_techniques", "action", "reference_images", "cast", "start_frame", "counts", "shot_id", "screen_side", "axis_change", "keep", "camera", "cut", "framing", "end_framing", "continuity", "location_ref"] {
        if let Some(v) = frame.get(key) {
            if !v.is_null() {
                params.entry(key.to_string()).or_insert(v.clone());
            }
        }
    }
    Value::Object(params)
}

fn labels(graph: &Value) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    if let Some(nodes) = graph.get("nodes").and_then(|v| v.as_array()) {
        for node in nodes {
            if let (Some(id), Some(form)) = (node.get("id").and_then(|v| v.as_str()), node.get("observed_form").and_then(|v| v.as_str())) {
                if !form.trim().is_empty() {
                    out.insert(id.to_string(), json!(form.trim()));
                }
            }
        }
    }
    out
}

fn render_name(key: &str, labels: &serde_json::Map<String, Value>) -> Option<String> {
    if let Some(v) = labels.get(key).and_then(|v| v.as_str()) {
        return Some(v.to_string());
    }
    if regex::Regex::new(r"^observed_\d+$").unwrap().is_match(key) {
        return None;
    }
    Some(key.to_string())
}

fn node_state_constraints(frame: &Value, labels: &serde_json::Map<String, Value>) -> Vec<String> {
    let mut clauses = Vec::new();
    if let Some(map) = frame.get("node_states").and_then(|v| v.as_object()) {
        let mut keys: Vec<_> = map.keys().cloned().collect();
        keys.sort();
        for key in keys {
            let value = &map[&key];
            if value.is_null() || value.as_str() == Some("") { continue; }
            if let Some(name) = render_name(&key, labels) {
                clauses.push(format!("node state {}: {}", name, value.as_str().map(|s| s.to_string()).unwrap_or_else(|| value.to_string())));
            }
        }
    }
    clauses
}

fn join_clauses(parts: &[String]) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut ordered = Vec::new();
    for part in parts {
        for piece in part.split(';') {
            let t = piece.trim();
            if t.is_empty() { continue; }
            let key = t.to_lowercase();
            if seen.insert(key) { ordered.push(t.to_string()); }
        }
    }
    ordered.join("; ")
}

fn frame_prompt(shared: &[String], frame: &Value, labels: &serde_json::Map<String, Value>) -> String {
    let mut clauses = shared.to_vec();
    for field in ["node_states", "motif_ownership", "object_states", "light_states", "material_states"] {
        if let Some(map) = frame.get(field).and_then(|v| v.as_object()) {
            let label = if field == "motif_ownership" { "motif ownership".to_string() } else if field.ends_with("_states") { format!("{} state", field.trim_end_matches("_states").replace('_', " ")) } else { field.replace('_', " ") };
            let mut keys: Vec<_> = map.keys().cloned().collect();
            keys.sort();
            for key in keys {
                let value = &map[&key];
                if value.is_null() { continue; }
                if let Some(name) = render_name(&key, labels) {
                    clauses.push(format!("{} {}: {}", label, name, value.as_str().unwrap_or("")));
                }
            }
        }
    }
    if let Some(arr) = frame.get("residue").and_then(|v| v.as_array()) {
        for item in arr { clauses.push(format!("residue persists: {}", item.as_str().unwrap_or(""))); }
    }
    if let Some(arr) = frame.get("convergence_sites").and_then(|v| v.as_array()) {
        for item in arr { clauses.push(format!("convergence remains observable at {}", item.as_str().unwrap_or(""))); }
    }
    let text = join_clauses(&clauses);
    if text.is_empty() { "evidenced frame state".into() } else { text }
}

fn fallback_frame(graph: &Value) -> Value {
    let mut states = serde_json::Map::new();
    if let Some(nodes) = graph.get("nodes").and_then(|v| v.as_array()) {
        for node in nodes {
            if let Some(id) = node.get("id").and_then(|v| v.as_str()) {
                states.insert(id.to_string(), node.get("target_state").cloned().unwrap_or(Value::Null));
            }
        }
    }
    let mut sites = Vec::new();
    if let Some(arr) = graph.get("convergence_sites").and_then(|v| v.as_array()) {
        for site in arr {
            if let Some(id) = site.get("site_id") { sites.push(id.clone()); }
        }
    }
    json!({
        "frame_id": "frame-001",
        "node_states": states,
        "motif_ownership": {},
        "object_states": {},
        "light_states": {},
        "material_states": {},
        "residue": graph.get("residue").cloned().unwrap_or(json!([])),
        "convergence_sites": sites,
        "prohibited_resets": [],
    })
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let graph = load(&arg_option(&args, "--graph").expect("--graph"));
    let storyboard = arg_option(&args, "--storyboard").map(|p| load(&p));
    let provider = arg_option(&args, "--provider").unwrap_or_else(|| "generic".into());
    let mut errors = Vec::new();
    if graph.get("validation").and_then(|v| v.get("status")).and_then(|v| v.as_str()) != Some("VALID") {
        errors.push("source graph is not VALID".to_string());
    }
    let graph_id = graph.get("graph_id").cloned().unwrap_or(Value::Null);
    if graph_id.is_null() || graph_id.as_str() == Some("") {
        errors.push("source graph_id missing".into());
    }
    let labels = labels(&graph);
    let mut shared = Vec::new();
    if let Some(surface) = graph.get("surface_output").and_then(|v| v.as_object()) {
        for key in ["geometry", "light", "material"] {
            if let Some(arr) = surface.get(key).and_then(|v| v.as_array()) {
                for item in arr { shared.push(item.as_str().unwrap_or("").to_string()); }
            }
        }
    }
    let source_frames = storyboard.as_ref().and_then(|s| s.get("frames")).and_then(|v| v.as_array()).cloned().unwrap_or_else(|| vec![fallback_frame(&graph)]);
    let mapping_frames: Vec<Value> = source_frames.iter().filter(|f| f.is_object()).cloned().collect();
    let mut frames = Vec::new();
    for (i, frame) in mapping_frames.iter().enumerate() {
        let prompt = frame_prompt(&shared, frame, &labels);
        frames.push(json!({
            "frame_id": frame.get("frame_id").cloned().unwrap_or(json!(format!("frame-{:03}", i+1))),
            "prompt": prompt,
            "state_constraints": node_state_constraints(frame, &labels),
            "continuity_from_previous": [],
            "provider_parameters": prompted_parameters(frame),
        }));
    }
    if frames.is_empty() { errors.push("no frames available for adaptation".into()); }
    let mut prohibited = BTreeSet::new();
    for frame in &source_frames {
        if let Some(arr) = frame.get("prohibited_resets").and_then(|v| v.as_array()) {
            for item in arr { prohibited.insert(item.as_str().unwrap_or("").to_string()); }
        }
    }
    let mut packet = json!({
        "schema_version": "1.0.0",
        "adapter_id": format!("kubrick-{}-adapter-v1", provider),
        "provider": provider,
        "source_graph_id": if graph_id.is_null() { json!("unknown") } else { graph_id },
        "mode": if storyboard.is_some() { "storyboard" } else { "single-frame" },
        "shared_constraints": {
            "visual_identity": shared,
            "continuity_rules": ["preserve graph identity", "preserve residue", "preserve ownership until explicitly changed"],
            "prohibited_resets": prohibited.into_iter().collect::<Vec<_>>(),
            "negative_constraints": ["no named esoterica", "no unexplained motif reset", "no continuity-breaking ownership change"],
        },
        "frames": frames,
        "private_state_policy": {"graph_mutation_allowed": false, "pattern_links_exposed": false, "lexicon_links_exposed": false},
        "validation": {"status": if errors.is_empty() { "VALID" } else { "INVALID" }, "errors": errors, "warnings": []},
    });
    if let Some(pc) = graph.get("production_constraints") {
        packet["shared_constraints"]["production_constraints"] = pc.clone();
    }
    let missing_duration = packet["frames"].as_array().map(|a| a.iter().all(|f| f.get("provider_parameters").and_then(|p| p.get("duration_seconds")).is_none())).unwrap_or(true);
    if missing_duration {
        packet["prep_warnings"] = json!([{
            "code": "DURATION_MISSING",
            "shot": "frame-001",
            "message": "shot frame-001 has no duration; using 8.0s",
            "recommendation": "set duration_seconds on the frame"
        }]);
    }
    let rendered = safe_dump(&packet);
    if let Some(out) = arg_option(&args, "--output") {
        let _ = write_text(Path::new(&out), &rendered);
    } else {
        println!("{}", rendered.trim_end_matches('\n'));
        println!();
    }
    std::process::exit(if packet["validation"]["status"] == "VALID" { 0 } else { 1 });
}
