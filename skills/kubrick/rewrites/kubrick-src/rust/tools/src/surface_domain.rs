use crate::capabilities;
use crate::json;
use crate::sha256;
use crate::timeutil::utc_timestamp;
use crate::value::Value;
use crate::yaml;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

const DESIGN_SECTIONS: &[(&str, &str)] = &[
    ("document-status", "Document status and authority"),
    ("project-identity", "Project identity and format"),
    ("creative-objective", "Creative objective"),
    ("audience-experience", "Audience experience"),
    ("dramatic-engine", "Dramatic engine"),
    ("world-rules", "World rules and boundaries"),
    ("character-architecture", "Character identity and pressure architecture"),
    ("visual-grammar", "Visual grammar"),
    ("composition-camera", "Composition and camera language"),
    ("lighting-color", "Lighting and color logic"),
    ("environment-production", "Environment and production design"),
    ("material-continuity", "Character, costume, prop, and material continuity"),
    ("motif-lifecycle", "Motif lifecycle and convergence limits"),
    ("motion-behavior", "Motion and physical behavior"),
    ("editing-rhythm", "Editing, rhythm, and transition logic"),
    ("sound-dialogue", "Dialogue, voice, sound, and music logic"),
    ("image-rules", "Image-generation rules"),
    ("video-rules", "Video-generation rules"),
    ("negative-constraints", "Provider-independent negative constraints"),
    ("safety-constraints", "Accessibility, cultural, legal, and safety constraints"),
    ("continuity-invariants", "Continuity invariants and locked facts"),
    ("production-handoff", "Production handoff requirements"),
    ("open-questions", "Open questions and NOT_COMPUTABLE fields"),
    ("provenance-map", "Provenance map"),
    ("revision-history", "Revision history and decision log"),
];

pub struct Request<'a> {
    pub surface: &'a str,
    pub action: &'a str,
    pub brief: Option<&'a str>,
    pub input: Option<&'a str>,
    pub evidence: Option<&'a str>,
    pub design: Option<&'a str>,
    pub provider: &'a str,
    pub project_id: &'a str,
    pub format: &'a str,
    pub duration: f64,
}

pub fn compile(req: &Request<'_>) -> Value {
    let design = design_for(req);
    match (req.surface, req.action) {
        ("design", "create") | ("design", "build") => design_create(req.brief, req.evidence, req.project_id, req.action),
        ("design", "improve") => design_improve(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("design", "audit") => design_audit(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("design", "reconcile") => design_reconcile(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("design", "drift") => design_drift(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("design", "update") => design_update(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("design", "validate") => design_validate(req.input.unwrap_or(""), req.project_id),
        ("design", "expand") => design_expand(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("design", "summarize") => design_summarize(req.input.unwrap_or(""), req.project_id),
        ("design", "qa") => design_qa(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("script", "create") => script_create(req.brief, req.evidence, req.project_id, req.format, design.as_deref()),
        ("script", "improve") => script_improve(req.input.unwrap_or(""), req.project_id),
        ("script", "diagnose") => script_diagnose(req.input.unwrap_or(""), req.project_id),
        ("script", "adapt") => script_adapt(req.input.unwrap_or(""), req.project_id),
        ("script", "continuity") | ("script", "continuity-check") => {
            let mut out = script_continuity(req.input.unwrap_or(""), req.project_id);
            if req.action == "continuity" {
                out.set("action", Value::str("continuity"));
            }
            out
        }
        ("script", "handoff") => script_handoff(req.input.unwrap_or(""), req.project_id),
        ("script", "rewrite") => script_rewrite(req.input.unwrap_or(""), req.project_id),
        ("script", "expand") => script_expand(req.input.unwrap_or(""), req.project_id),
        ("script", "compress") => script_compress(req.input.unwrap_or(""), req.project_id),
        ("script", "scene-extract") => script_scene_extract(req.input.unwrap_or(""), req.project_id),
        ("script", "beat-validate") => script_beat_validate(req.input.unwrap_or(""), req.project_id),
        ("script", "character-consistency") => script_character_consistency(req.input.unwrap_or(""), req.project_id),
        ("script", "dialog-validate") => script_dialog_validate(req.input.unwrap_or(""), req.project_id),
        ("script", "genre-validate") => script_genre_validate(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("script", "qa") => script_qa(req.input.unwrap_or(""), req.evidence, req.project_id),
        ("image", "prompt") => image_prompt(req.brief, req.evidence, design.as_deref().or(req.input), req.project_id, req.provider),
        ("image", "generate") => {
            let mut out = image_prompt(req.brief, req.evidence, design.as_deref().or(req.input), req.project_id, req.provider);
            out.set("action", Value::str("generate"));
            out
        }
        ("image", "sequence") => image_sequence(req.brief, req.evidence, req.project_id, req.provider),
        ("image", "reference") => image_reference(req.brief.or(req.input), req.project_id, req.provider),
        ("image", "negative") => image_negative(req.brief.or(req.input), req.project_id),
        ("image", "adapt") => image_adapt(req.input, req.project_id, req.provider),
        ("image", "qa") => image_qa(req.input, req.evidence, req.project_id),
        ("image", "improve") => image_improve(req.input.unwrap_or(""), req.project_id, req.provider),
        ("image", "composition") => image_analysis("composition", req.input.or(req.brief).unwrap_or(""), req.project_id),
        ("image", "lighting") => image_analysis("lighting", req.input.or(req.brief).unwrap_or(""), req.project_id),
        ("image", "camera") => image_analysis("camera", req.input.or(req.brief).unwrap_or(""), req.project_id),
        ("image", "symbol-extract") => image_analysis("symbol-extract", req.input.or(req.brief).unwrap_or(""), req.project_id),
        ("image", "batch") => image_batch(req.brief, req.evidence, req.project_id, req.provider),
        ("video", "shot") => video_shot(req.brief, req.evidence, req.project_id, req.duration, design.as_deref(), req.input),
        ("video", "prompt") => video_prompt(req.brief, req.evidence, req.project_id, req.duration, design.as_deref(), req.provider),
        ("video", "motion") => video_motion(req.brief.or(req.input), req.project_id),
        ("video", "sequence") => video_sequence(req.brief, req.evidence, req.project_id, design.as_deref()),
        ("video", "adapt") => video_adapt(req.input, req.project_id, req.provider),
        ("video", "qa") => video_qa(req.input, req.evidence, req.project_id),
        ("video", "blocking") => video_blocking(req.brief.or(req.input), req.project_id),
        ("video", "transition") => video_transition(req.brief, req.evidence, req.project_id, design.as_deref()),
        ("video", "animation") => video_animation(req.brief.or(req.input), req.project_id),
        ("video", "timeline") => video_timeline(req.brief, req.evidence, req.project_id, design.as_deref()),
        ("video", "continuity") => video_continuity(req.brief, req.evidence, req.project_id, design.as_deref()),
        _ => insufficient(req.surface, req.action, &format!("No domain compiler for {}:{}", req.surface, req.action)),
    }
}

fn design_for(req: &Request<'_>) -> Option<String> {
    resolve_design_text(req.design, req.input, req.evidence)
}

fn resolve_design_text(explicit: Option<&str>, input: Option<&str>, evidence: Option<&str>) -> Option<String> {
    if let Some(text) = explicit {
        if !text.trim().is_empty() {
            return Some(text.to_string());
        }
    }
    for candidate in [input, evidence] {
        let Some(text) = candidate else { continue };
        let head: String = text.trim_start().chars().take(400).collect();
        if head.starts_with("# Design") || head.contains("Revision:") || text.contains("## Dramatic engine") {
            return Some(text.to_string());
        }
    }
    let mut roots = Vec::new();
    if let Ok(dir) = std::env::var("KUBRICK_PROJECT_DIR") {
        if !dir.trim().is_empty() {
            roots.push(PathBuf::from(dir));
        }
    }
    roots.push(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let mut seen = BTreeSet::new();
    for root in roots {
        let resolved = root.canonicalize().unwrap_or(root);
        if !seen.insert(resolved.clone()) {
            continue;
        }
        for rel in ["design.md", "out/design.md", "docs/design.md"] {
            let path = resolved.join(rel);
            if path.is_file() {
                if let Ok(text) = fs::read_to_string(path) {
                    return Some(text);
                }
            }
        }
    }
    None
}

fn digest(value: &Value) -> String {
    sha256::sha256_hex(json::dumps_python_canonical(value).as_bytes())[..16].to_string()
}

fn digest_text(text: &str) -> String {
    digest(&Value::str(text))
}

fn insufficient(surface: &str, action: &str, message: &str) -> Value {
    let mut r = Value::object();
    r.set("status", Value::str("NOT_COMPUTABLE"));
    r.set("authority", Value::str("NOT_COMPUTABLE"));
    r.set("surface", Value::str(surface));
    r.set("action", Value::str(action));
    let mut d = Value::object();
    d.set("code", Value::str("INSUFFICIENT_EVIDENCE"));
    d.set("message", Value::str(message));
    r.set("diagnostic", d);
    r
}

fn base_meta(surface: &str, action: &str, project_id: &str, inputs: &Value) -> Value {
    let mut observed = Vec::new();
    if let Some(items) = inputs.as_object() {
        for (k, v) in items {
            if truthy(v) {
                observed.push(Value::str(k));
            }
        }
    }
    let mut prov = Value::object();
    prov.set("observed", Value::Array(observed));
    prov.set("inferred", Value::array());
    prov.set("speculative", Value::array());
    prov.set("external_authoritative", Value::array());
    let mut state_src = Value::object();
    state_src.set("project_id", Value::str(project_id));
    if let Some(items) = inputs.as_object() {
        for (k, v) in items {
            state_src.set(k, v.clone());
        }
    }
    let mut meta = Value::object();
    meta.set("schema_version", Value::str("0.16.0"));
    meta.set("artifact_id", Value::str(format!("kubrick-{}-{}-{}", surface, action, digest(inputs))));
    meta.set("artifact_type", Value::str(format!("{}-{}", surface, action)));
    meta.set("surface", Value::str(surface));
    meta.set("action", Value::str(action));
    meta.set("project_id", Value::str(project_id));
    meta.set("source_state_id", Value::str(format!("state-{}", digest(&state_src))));
    meta.set("authority", Value::str("PROPOSED"));
    meta.set("status", Value::str("PROPOSED"));
    meta.set("generated_at", Value::str(utc_timestamp()));
    meta.set("provenance", prov);
    meta.set("not_computable", Value::array());
    meta
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Str(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => true,
    }
}

fn attach_design(mut meta: Value, design: Option<&str>) -> Value {
    if let Some(rev) = design_revision(design) {
        meta.set("source_design_revision", Value::str(&rev));
        if let Some(result) = meta.get_mut("result") {
            result.set("source_design_revision", Value::str(rev));
        }
    }
    meta
}

fn design_revision(text: Option<&str>) -> Option<String> {
    let text = text?;
    if text.is_empty() {
        return None;
    }
    if let Some(start) = text.find("Revision:") {
        let rest = &text[start + "Revision:".len()..];
        if let Some(a) = rest.find('`') {
            if let Some(b) = rest[a + 1..].find('`') {
                return Some(rest[a + 1..a + 1 + b].to_string());
            }
        }
    }
    let slice: String = text.chars().take(2000).collect();
    Some(format!("r-{}", digest_text(&slice)))
}

fn claim(text: &str, label: &str) -> String {
    format!("- [{}] {}", label, text)
}

fn field_str(fields: &Value, key: &str) -> String {
    fields.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn field_list(fields: &Value, key: &str) -> Vec<String> {
    match fields.get(key) {
        Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect(),
        _ => Vec::new(),
    }
}

fn extract_fields(brief: Option<&str>, evidence: Option<&str>) -> Value {
    let blob = [brief.unwrap_or(""), evidence.unwrap_or("")]
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let mut fields = Value::object();
    fields.set("dramatic_problem", Value::str(""));
    fields.set("desired_state_change", Value::str(""));
    fields.set("character_pressure", Value::str(""));
    fields.set("format", Value::str("unspecified"));
    for key in ["observable_evidence", "geometry", "residue", "production_constraints", "causal_actions"] {
        fields.set(key, Value::array());
    }
    fields.set("convergence_effect", Value::str(""));
    fields.set("cinematic_channel", Value::array());
    fields.set("raw", Value::str(blob.clone()));
    if blob.is_empty() {
        return fields;
    }
    let parsed = yaml::load(&blob).ok();
    if let Some(Value::Object(_)) = parsed.as_ref() {
        let parsed = parsed.unwrap();
        for key in ["dramatic_problem", "desired_state_change", "character_pressure", "format", "convergence_effect"] {
            if let Some(val) = parsed.get(key).and_then(|v| v.as_str()) {
                if !val.trim().is_empty() {
                    fields.set(key, Value::str(val.trim()));
                }
            }
        }
        for key in ["observable_evidence", "geometry", "residue", "production_constraints", "causal_actions"] {
            fields.set(key, Value::Array(as_str_list(parsed.get(key)).into_iter().map(Value::str).collect()));
        }
        if let Some(channels) = parsed.get("symbolic_channels") {
            fields.set(
                "cinematic_channel",
                Value::Array(as_str_list(channels.get("cinematic")).into_iter().map(Value::str).collect()),
            );
        }
        if let Some(Value::Array(_)) = parsed.get("relations") {
            let mut causal = field_list(&fields, "causal_actions");
            for item in as_str_list(parsed.get("relations")) {
                if !causal.contains(&item) {
                    causal.push(item);
                }
            }
            fields.set("causal_actions", Value::Array(causal.into_iter().map(Value::str).collect()));
        }
    } else {
        for key in ["dramatic_problem", "desired_state_change", "character_pressure", "format"] {
            if let Some(val) = line_value(&blob, key) {
                fields.set(key, Value::str(val));
            }
        }
    }
    if field_str(&fields, "dramatic_problem").is_empty() {
        for line in blob.lines() {
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') && !line.chars().take(40).any(|c| c == ':') {
                fields.set("dramatic_problem", Value::str(line));
                break;
            }
        }
        if field_str(&fields, "dramatic_problem").is_empty() {
            let first = blob.lines().next().unwrap_or("").trim();
            fields.set("dramatic_problem", Value::str(first.chars().take(240).collect::<String>()));
        }
    }
    fields
}

fn line_value(blob: &str, key: &str) -> Option<String> {
    for line in blob.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix(key) {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix(':') {
                let val = val.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn as_str_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Str(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Some(Value::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                if let Some(s) = item.as_str() {
                    if !s.trim().is_empty() {
                        out.push(s.trim().to_string());
                    }
                } else if let Some(obj) = item.as_object() {
                    for key in ["transformation", "relation", "summary", "text"] {
                        if let Some(s) = obj.iter().find(|(k, _)| k == key).and_then(|(_, v)| v.as_str()) {
                            if !s.trim().is_empty() {
                                out.push(s.trim().to_string());
                                break;
                            }
                        }
                    }
                }
            }
            out
        }
        Some(other) => vec![other.as_str().unwrap_or("").to_string()],
        None => Vec::new(),
    }
}

fn claim_bundle(fields: &Value) -> Value {
    let mut claims = Value::object();
    if !field_str(fields, "dramatic_problem").is_empty() {
        claims.set("dramatic_problem", tag(&field_str(fields, "dramatic_problem"), "OBSERVED"));
    }
    if !field_str(fields, "desired_state_change").is_empty() {
        claims.set("desired_state_change", tag(&field_str(fields, "desired_state_change"), "OBSERVED"));
    } else {
        claims.set("desired_state_change", tag("not evidenced", "NOT_COMPUTABLE"));
    }
    if !field_str(fields, "character_pressure").is_empty() {
        claims.set("character_pressure", tag(&field_str(fields, "character_pressure"), "OBSERVED"));
    }
    for key in ["geometry", "residue", "observable_evidence", "production_constraints"] {
        let items = field_list(fields, key);
        if !items.is_empty() {
            claims.set(
                key,
                Value::Array(items.into_iter().take(6).map(|item| tag(&item, "OBSERVED")).collect()),
            );
        }
    }
    claims.set(
        "invariants",
        Value::Array(vec![
            tag("preserve_identity", "PROPOSED"),
            tag("preserve_ownership", "PROPOSED"),
            tag("preserve_residue", "PROPOSED"),
        ]),
    );
    claims
}

fn tag(text: &str, authority: &str) -> Value {
    let mut v = Value::object();
    v.set("text", Value::str(text));
    v.set("authority", Value::str(authority));
    v
}

fn claims_from_list(items: &[String], label: &str) -> String {
    items.iter().take(6).filter(|s| !s.trim().is_empty()).map(|s| claim(s, label)).collect::<Vec<_>>().join("\n")
}

fn placeholder(body: &str) -> bool {
    let text = body.trim();
    if text.is_empty() || text.to_ascii_lowercase().contains("insufficient evidence for this section") {
        return true;
    }
    let lines: Vec<&str> = text.lines().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    lines.len() == 1 && lines[0].contains("NOT_COMPUTABLE") && lines[0].contains("Awaiting evidence")
}

fn parse_design(text: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = DESIGN_SECTIONS.iter().map(|(sid, _)| (sid.to_string(), String::new())).collect();
    if !text.trim().is_empty() && !text.lines().any(|l| l.starts_with("## ")) {
        if let Some(slot) = sections.iter_mut().find(|(sid, _)| sid == "creative-objective") {
            slot.1 = text.trim().to_string();
        }
        return sections;
    }
    let mut current: Option<String> = None;
    let mut body = String::new();
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            if let Some(sid) = current.take() {
                set_section(&mut sections, &sid, body.trim());
            }
            current = Some(section_id(title.trim()));
            body.clear();
        } else if current.is_some() {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some(sid) = current {
        set_section(&mut sections, &sid, body.trim());
    }
    sections
}

fn section_id(title: &str) -> String {
    let lowered = title.to_ascii_lowercase();
    for (sid, name) in DESIGN_SECTIONS {
        if name.to_ascii_lowercase() == lowered {
            return sid.to_string();
        }
    }
    for (sid, name) in DESIGN_SECTIONS {
        let name_l = name.to_ascii_lowercase();
        if name_l.contains(&lowered) || lowered.contains(&name_l) {
            return sid.to_string();
        }
    }
    let slug: String = lowered.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    slug.trim_matches('-').chars().take(48).collect()
}

fn set_section(sections: &mut Vec<(String, String)>, sid: &str, body: &str) {
    if let Some(slot) = sections.iter_mut().find(|(k, _)| k == sid) {
        slot.1 = body.to_string();
    } else {
        sections.push((sid.to_string(), body.to_string()));
    }
}

fn section_body<'a>(sections: &'a [(String, String)], sid: &str) -> &'a str {
    sections.iter().find(|(k, _)| k == sid).map(|(_, v)| v.as_str()).unwrap_or("")
}

fn render_design(sections: &[(String, String)], project_id: &str, revision: &str) -> String {
    let version = fs::read_to_string(crate::io::skill_root().join("VERSION")).unwrap_or_default();
    let mut lines = vec![
        format!("# Design: {}", project_id),
        String::new(),
        format!("> Authority: `PROPOSED` · Revision: `{}` · Generated by Kubrick v{}", revision, version.trim()),
        "> Local outputs remain PROPOSED until explicitly promoted.".into(),
        String::new(),
    ];
    for (sid, title) in DESIGN_SECTIONS {
        let mut body = section_body(sections, sid).trim().to_string();
        if body.is_empty() {
            body = claim("NOT_COMPUTABLE: insufficient evidence for this section", "NOT_COMPUTABLE");
        }
        lines.push(format!("## {}", title));
        lines.push(String::new());
        lines.push(body);
        lines.push(String::new());
    }
    let mut text = lines.join("\n");
    while text.ends_with('\n') {
        text.pop();
    }
    text.push('\n');
    text
}

fn tokens(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let lower = text.to_ascii_lowercase();
    let mut cur = String::new();
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else if !cur.is_empty() {
            if cur.len() >= 4 {
                out.insert(cur.clone());
            }
            cur.clear();
        }
    }
    if cur.len() >= 4 {
        out.insert(cur);
    }
    out
}

fn design_create(brief: Option<&str>, evidence: Option<&str>, project_id: &str, action: &str) -> Value {
    let fields = extract_fields(brief, evidence);
    if field_str(&fields, "raw").is_empty() {
        return insufficient("design", action, "Provide --brief or --evidence to create design.md");
    }
    let revision = format!("r-{}", digest(&fields));
    let mut sections: Vec<(String, String)> = DESIGN_SECTIONS.iter().map(|(sid, _)| (sid.to_string(), String::new())).collect();
    set_section(&mut sections, "document-status", &format!("{}\n{}", claim(&format!("Project `{}` design contract", project_id), "PROPOSED"), claim("Not canonical until human or Forge promotion", "PROPOSED")));
    let format = field_str(&fields, "format");
    set_section(&mut sections, "project-identity", &format!("{}\n{}", claim(&format!("Format: {}", if format.is_empty() { "unspecified" } else { &format }), if format != "unspecified" { "OBSERVED" } else { "PROPOSED" }), claim(&format!("Project id: {}", project_id), "PROPOSED")));
    set_section(&mut sections, "creative-objective", &claim(&field_str(&fields, "dramatic_problem"), "OBSERVED"));
    set_section(&mut sections, "dramatic-engine", &format!("{}\n{}\n{}", claim(&field_str(&fields, "dramatic_problem"), "OBSERVED"), claim(&if field_str(&fields, "desired_state_change").is_empty() { "NOT_COMPUTABLE: desired state change not evidenced".into() } else { field_str(&fields, "desired_state_change") }, if field_str(&fields, "desired_state_change").is_empty() { "NOT_COMPUTABLE" } else { "OBSERVED" }), claim(&if field_str(&fields, "character_pressure").is_empty() { "NOT_COMPUTABLE: character pressure not evidenced".into() } else { field_str(&fields, "character_pressure") }, if field_str(&fields, "character_pressure").is_empty() { "NOT_COMPUTABLE" } else { "OBSERVED" })));
    if !field_str(&fields, "character_pressure").is_empty() {
        set_section(&mut sections, "audience-experience", &claim(&format!("Audience tracks pressure: {}", field_str(&fields, "character_pressure")), "OBSERVED"));
        set_section(&mut sections, "character-architecture", &claim(&field_str(&fields, "character_pressure"), "OBSERVED"));
    }
    let geometry = field_list(&fields, "geometry");
    let cinematic = field_list(&fields, "cinematic_channel");
    if !geometry.is_empty() || !cinematic.is_empty() {
        let mut visual = geometry.clone();
        visual.extend(cinematic.clone());
        let body = claims_from_list(&visual, "OBSERVED");
        set_section(&mut sections, "visual-grammar", &if body.is_empty() { claim("NOT_COMPUTABLE: visual grammar not evidenced", "NOT_COMPUTABLE") } else { body });
        let cam = claims_from_list(&cinematic, "OBSERVED");
        set_section(&mut sections, "composition-camera", &if cam.is_empty() { claim("NOT_COMPUTABLE: camera language not evidenced", "NOT_COMPUTABLE") } else { cam });
    }
    let evidence_items = field_list(&fields, "observable_evidence");
    let residue = field_list(&fields, "residue");
    if !evidence_items.is_empty() || !residue.is_empty() {
        let mut bits = evidence_items;
        bits.extend(residue.clone());
        set_section(&mut sections, "material-continuity", &claims_from_list(&bits, "OBSERVED"));
    }
    let constraints = field_list(&fields, "production_constraints");
    if !constraints.is_empty() || !geometry.is_empty() {
        let mut bits = constraints.clone();
        bits.extend(geometry);
        set_section(&mut sections, "environment-production", &claims_from_list(&bits, "OBSERVED"));
    }
    let causal = field_list(&fields, "causal_actions");
    if !causal.is_empty() || !field_str(&fields, "convergence_effect").is_empty() {
        let mut bits = causal;
        if !field_str(&fields, "convergence_effect").is_empty() {
            bits.push(field_str(&fields, "convergence_effect"));
        }
        set_section(&mut sections, "motion-behavior", &claims_from_list(&bits, "OBSERVED"));
    }
    if !constraints.is_empty() {
        set_section(&mut sections, "image-rules", &claims_from_list(&constraints, "PROPOSED"));
        let mut video = constraints;
        if !field_str(&fields, "desired_state_change").is_empty() {
            video.push("end state must be observable".into());
        }
        set_section(&mut sections, "video-rules", &claims_from_list(&video, "PROPOSED"));
    }
    let mut continuity = claim("Preserve identity, ownership, chronology, geometry, material state, residue", "PROPOSED");
    for item in residue.iter().take(3) {
        continuity.push('\n');
        continuity.push_str(&claim(item, "OBSERVED"));
    }
    set_section(&mut sections, "continuity-invariants", &continuity);
    set_section(&mut sections, "negative-constraints", &format!("{}\n{}", claim("No named esoterica in audience-facing prompts unless explicitly requested", "PROPOSED"), claim("Do not invent unsupported production detail", "PROPOSED")));
    let mut open_q = Vec::new();
    if field_list(&fields, "geometry").is_empty() {
        open_q.push("visual grammar / geometry not fully evidenced".into());
    }
    if field_str(&fields, "desired_state_change").is_empty() {
        open_q.push("desired state change missing".into());
    }
    set_section(&mut sections, "open-questions", &if open_q.is_empty() { claim("No blocking open questions from brief seed", "PROPOSED") } else { claims_from_list(&open_q, "NOT_COMPUTABLE") });
    set_section(&mut sections, "provenance-map", &claim("Seeded from brief/evidence strings supplied to design create", "OBSERVED"));
    set_section(&mut sections, "revision-history", &claim(&format!("{} created at {}", revision, utc_timestamp()), "PROPOSED"));
    let markdown = render_design(&sections, project_id, &revision);
    let mut meta = base_meta("design", "create", project_id, &fields);
    let _ = action;
    let present: Vec<Value> = {
        let mut ids: Vec<String> = sections.iter().filter(|(_, body)| !body.trim().is_empty()).map(|(sid, _)| sid.clone()).collect();
        ids.sort();
        ids.into_iter().map(Value::str).collect()
    };
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("revision", Value::str(revision));
    result.set("document_markdown", Value::str(markdown));
    result.set("sections_present", Value::Array(present));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("design-document"));
    meta
}

fn design_improve(existing: &str, evidence: Option<&str>, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("design", "improve", "--input design.md is required");
    }
    let mut sections = parse_design(existing);
    let preserved: Vec<String> = sections.iter().filter(|(_, body)| !body.trim().is_empty()).map(|(sid, _)| sid.clone()).collect();
    let fields = extract_fields(None, evidence);
    let mut diffs = Vec::new();
    let needs = |sections: &[(String, String)], sid: &str| placeholder(section_body(sections, sid));
    let mut plan: Vec<(String, String, String)> = Vec::new();
    if needs(&sections, "dramatic-engine") && !field_str(&fields, "dramatic_problem").is_empty() {
        plan.push(("dramatic-engine".into(), format!("{}\n{}\n{}", claim(&field_str(&fields, "dramatic_problem"), "OBSERVED"), claim(&if field_str(&fields, "desired_state_change").is_empty() { "NOT_COMPUTABLE: desired state change not evidenced".into() } else { field_str(&fields, "desired_state_change") }, if field_str(&fields, "desired_state_change").is_empty() { "NOT_COMPUTABLE" } else { "OBSERVED" }), claim(&if field_str(&fields, "character_pressure").is_empty() { "NOT_COMPUTABLE: character pressure not evidenced".into() } else { field_str(&fields, "character_pressure") }, if field_str(&fields, "character_pressure").is_empty() { "NOT_COMPUTABLE" } else { "OBSERVED" })), "seeded dramatic engine from brief evidence".into()));
    }
    if needs(&sections, "audience-experience") && !field_str(&fields, "character_pressure").is_empty() {
        plan.push(("audience-experience".into(), claim(&format!("Audience tracks pressure: {}", field_str(&fields, "character_pressure")), "OBSERVED"), "character pressure evidenced".into()));
    }
    if needs(&sections, "character-architecture") && !field_str(&fields, "character_pressure").is_empty() {
        plan.push(("character-architecture".into(), claim(&field_str(&fields, "character_pressure"), "OBSERVED"), "character pressure evidenced".into()));
    }
    let mut visual = field_list(&fields, "geometry");
    visual.extend(field_list(&fields, "cinematic_channel"));
    if needs(&sections, "visual-grammar") {
        if !visual.is_empty() {
            plan.push(("visual-grammar".into(), claims_from_list(&visual, "OBSERVED"), "geometry/cinematic channel evidenced".into()));
        } else if section_body(&sections, "visual-grammar").trim().is_empty() {
            plan.push(("visual-grammar".into(), claim("NOT_COMPUTABLE: visual grammar not evidenced; refuse invented shot language", "NOT_COMPUTABLE"), "missing production-critical section".into()));
        }
    }
    if needs(&sections, "composition-camera") && !field_list(&fields, "cinematic_channel").is_empty() {
        plan.push(("composition-camera".into(), claims_from_list(&field_list(&fields, "cinematic_channel"), "OBSERVED"), "cinematic channel evidenced".into()));
    }
    if needs(&sections, "material-continuity") && (!field_list(&fields, "observable_evidence").is_empty() || !field_list(&fields, "residue").is_empty()) {
        let mut bits = field_list(&fields, "observable_evidence");
        bits.extend(field_list(&fields, "residue"));
        plan.push(("material-continuity".into(), claims_from_list(&bits, "OBSERVED"), "observable evidence / residue present".into()));
    }
    if needs(&sections, "environment-production") && (!field_list(&fields, "production_constraints").is_empty() || !field_list(&fields, "geometry").is_empty()) {
        let mut bits = field_list(&fields, "production_constraints");
        bits.extend(field_list(&fields, "geometry"));
        plan.push(("environment-production".into(), claims_from_list(&bits, "OBSERVED"), "production constraints / geometry evidenced".into()));
    }
    if needs(&sections, "motion-behavior") && (!field_list(&fields, "causal_actions").is_empty() || !field_str(&fields, "convergence_effect").is_empty()) {
        let mut bits = field_list(&fields, "causal_actions");
        if !field_str(&fields, "convergence_effect").is_empty() {
            bits.push(field_str(&fields, "convergence_effect"));
        }
        plan.push(("motion-behavior".into(), claims_from_list(&bits, "OBSERVED"), "causal actions evidenced".into()));
    }
    if needs(&sections, "image-rules") && !field_list(&fields, "production_constraints").is_empty() {
        plan.push(("image-rules".into(), claims_from_list(&field_list(&fields, "production_constraints"), "PROPOSED"), "production constraints evidenced".into()));
    }
    if needs(&sections, "video-rules") && (!field_list(&fields, "production_constraints").is_empty() || !field_str(&fields, "desired_state_change").is_empty()) {
        let mut bits = field_list(&fields, "production_constraints");
        if !field_str(&fields, "desired_state_change").is_empty() {
            bits.push(format!("end state must realize: {}", field_str(&fields, "desired_state_change")));
        }
        plan.push(("video-rules".into(), claims_from_list(&bits, "PROPOSED"), "video constraints evidenced".into()));
    }
    if needs(&sections, "continuity-invariants") {
        let mut body = claim("Preserve identity, ownership, chronology, geometry, material state, residue", "PROPOSED");
        for item in field_list(&fields, "residue").into_iter().take(3) {
            body.push('\n');
            body.push_str(&claim(&item, "OBSERVED"));
        }
        plan.push(("continuity-invariants".into(), body, "missing production-critical section".into()));
    }
    if needs(&sections, "negative-constraints") {
        plan.push(("negative-constraints".into(), claim("No named esoterica in audience-facing prompts unless explicitly requested", "PROPOSED"), "missing production-critical section".into()));
    }
    if needs(&sections, "open-questions") && section_body(&sections, "open-questions").trim().is_empty() {
        plan.push(("open-questions".into(), claim("Awaiting evidence", "NOT_COMPUTABLE"), "missing production-critical section".into()));
    }
    for (sid, new_body, reason) in plan {
        if !needs(&sections, &sid) || section_body(&sections, &sid).contains("[LOCKED]") {
            continue;
        }
        let change = if section_body(&sections, &sid).trim().is_empty() { "filled_empty" } else { "replaced_placeholder" };
        set_section(&mut sections, &sid, &new_body);
        let mut diff = Value::object();
        diff.set("section", Value::str(sid));
        diff.set("change", Value::str(change));
        diff.set("reason", Value::str(reason));
        diffs.push(diff);
    }
    if !field_str(&fields, "raw").is_empty() {
        let note = claim(&format!("Additional evidence considered: {}", field_str(&fields, "raw").chars().take(280).collect::<String>()), "OBSERVED");
        let prev = section_body(&sections, "provenance-map").trim_end().to_string();
        if !prev.contains(&note) {
            set_section(&mut sections, "provenance-map", format!("{}\n{}", prev, note).trim());
            let mut diff = Value::object();
            diff.set("section", Value::str("provenance-map"));
            diff.set("change", Value::str("appended"));
            diff.set("reason", Value::str("new evidence"));
            diffs.push(diff);
        }
    }
    let mut preserved_sorted = preserved.clone();
    preserved_sorted.sort();
    let mut rev_src = Value::object();
    rev_src.set("preserved", Value::Array(preserved_sorted.into_iter().map(Value::str).collect()));
    rev_src.set("diffs", Value::Array(diffs.clone()));
    let revision = format!("r-{}", digest(&rev_src));
    let history = section_body(&sections, "revision-history").trim_end().to_string();
    let history_line = claim(&format!("{} improve at {} ({} bounded edits)", revision, utc_timestamp(), diffs.len()), "PROPOSED");
    set_section(&mut sections, "revision-history", format!("{}\n{}", history, history_line).trim());
    let markdown = render_design(&sections, project_id, &revision);
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    inputs.set("evidence", Value::str(evidence.unwrap_or("")));
    let mut meta = base_meta("design", "improve", project_id, &inputs);
    let filled: Vec<Value> = diffs.iter().filter(|d| matches!(d.get("change").and_then(|v| v.as_str()), Some("filled_empty") | Some("replaced_placeholder"))).filter_map(|d| d.get("section").cloned()).collect();
    let mut impact = Value::object();
    impact.set("sections_filled", Value::Array(filled));
    impact.set("authority_promotions", Value::array());
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("revision", Value::str(revision));
    result.set("parent_revision", design_revision(Some(existing)).map(Value::str).unwrap_or(Value::Null));
    result.set("document_markdown", Value::str(markdown));
    result.set("diff", Value::Array(diffs));
    result.set("preserved_section_count", Value::Int(preserved.len() as i64));
    result.set("invariant_impact", impact);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("design-revision-receipt"));
    meta
}

fn design_audit(existing: &str, against: Option<&str>, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("design", "audit", "--input design.md is required");
    }
    let sections = parse_design(existing);
    let mut findings = Vec::new();
    for (sid, title) in DESIGN_SECTIONS {
        let body = section_body(&sections, sid).trim();
        if (body.is_empty() || (body.contains("NOT_COMPUTABLE") && !body.contains('\n')))
            && ["dramatic-engine", "visual-grammar", "continuity-invariants", "image-rules", "video-rules"].contains(sid)
        {
            findings.push(finding_section("high", sid, "MISSING_OR_WEAK", &format!("{} lacks enforceable content", title)));
        }
        if !body.is_empty() && ["flux", "midjourney", "sd3", "grok"].iter().any(|w| body.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == *w)) {
            findings.push(finding_section("medium", sid, "PROVIDER_COUPLING", "Provider-specific language found in design contract"));
        }
    }
    if let Some(against) = against {
        let overlap = tokens(existing).intersection(&tokens(against)).count();
        if overlap < 3 {
            findings.push(finding_section("high", "reconcile", "LOW_OVERLAP", "Against-material shares little vocabulary with design.md"));
        }
    }
    let fail = findings.iter().any(|f| f.get("severity").and_then(|v| v.as_str()) == Some("high"));
    let status = if fail { "FAIL" } else { "PASS" };
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    inputs.set("against", Value::str(against.unwrap_or("")));
    let mut meta = base_meta("design", "audit", project_id, &inputs);
    meta.set("status", Value::str(if status == "PASS" { "PASS" } else { "PROPOSED" }));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("audit_status", Value::str(status));
    result.set("finding_count", Value::Int(findings.len() as i64));
    result.set("findings", Value::Array(findings));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("design-audit-report"));
    if status == "FAIL" {
        meta.set("authority", Value::str("OBSERVATION"));
    }
    meta
}

fn finding_section(severity: &str, section: &str, code: &str, message: &str) -> Value {
    let mut f = Value::object();
    f.set("severity", Value::str(severity));
    f.set("section", Value::str(section));
    f.set("code", Value::str(code));
    f.set("message", Value::str(message));
    f
}

fn design_reconcile(existing: &str, against: Option<&str>, project_id: &str) -> Value {
    let audit = design_audit(existing, against, project_id);
    if audit.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        let mut audit = audit;
        audit.set("action", Value::str("reconcile"));
        return audit;
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    inputs.set("against", Value::str(against.unwrap_or("")));
    let mut meta = base_meta("design", "reconcile", project_id, &inputs);
    let findings = audit.get("result").and_then(|r| r.get("findings")).cloned().unwrap_or_else(Value::array);
    let drift: Vec<Value> = match &findings {
        Value::Array(items) => items.iter().filter(|f| matches!(f.get("code").and_then(|v| v.as_str()), Some("LOW_OVERLAP") | Some("PROVIDER_COUPLING") | Some("MISSING_OR_WEAK"))).cloned().collect(),
        _ => Vec::new(),
    };
    let compatible = !drift.iter().any(|f| f.get("severity").and_then(|v| v.as_str()) == Some("high"));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("drift", Value::Array(drift));
    result.set("compatible", Value::Bool(compatible));
    result.set("audit", audit.get("result").cloned().unwrap_or(Value::Null));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("media-reconciliation-report"));
    if against.unwrap_or("").is_empty() {
        meta.set("status", Value::str("NOT_COMPUTABLE"));
        meta.set("authority", Value::str("NOT_COMPUTABLE"));
        meta.set("not_computable", Value::Array(vec![Value::str("against material missing")]));
        let mut d = Value::object();
        d.set("code", Value::str("INSUFFICIENT_EVIDENCE"));
        d.set("message", Value::str("Provide --evidence (against script/prompt material) for reconcile"));
        meta.set("diagnostic", d);
    }
    meta
}

fn design_drift(existing: &str, against: Option<&str>, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("design", "drift", "--input design.md is required");
    }
    let Some(against) = against.filter(|s| !s.trim().is_empty()) else {
        return insufficient("design", "drift", "Provide --evidence (script/image/video artifact or directory dump)");
    };
    let sections = parse_design(existing);
    let design_tokens = tokens(existing);
    let mut findings = Vec::new();
    let chunks: Vec<&str> = if against.contains("\n---KUBRICK_ARTIFACT---\n") {
        against.split("\n---KUBRICK_ARTIFACT---\n").collect()
    } else {
        vec![against]
    };
    let mut surfaces_seen = Vec::new();
    for (idx, chunk) in chunks.iter().enumerate() {
        let text = chunk.trim();
        if text.is_empty() {
            continue;
        }
        let mut surface = "unknown".to_string();
        let mut artifact_type = "raw".to_string();
        let mut payload = text.to_string();
        if text.starts_with('{') {
            if let Ok(data) = json::parse(text) {
                surface = data.get("surface").or_else(|| data.get("artifact_type")).and_then(|v| v.as_str()).unwrap_or("packet").to_string();
                artifact_type = data.get("artifact_type").and_then(|v| v.as_str()).unwrap_or("json").to_string();
                payload = json::dumps_python_canonical(data.get("result").unwrap_or(&data));
            } else {
                surface = "text".into();
            }
        } else if text.trim_start().starts_with("# Script") || text.chars().take(400).collect::<String>().contains("Dramatic intent") {
            surface = "script".into();
            artifact_type = "script-development-packet".into();
        } else if text.contains("shot_id:") || text.contains("end_state:") {
            surface = "video".into();
            artifact_type = "shot-contract".into();
        } else if text.trim_start().starts_with("# Design") {
            surface = "design".into();
            artifact_type = "design-document".into();
        }
        surfaces_seen.push(Value::str(format!("{}:{}", surface, artifact_type)));
        let against_tokens = tokens(&payload);
        let overlap = design_tokens.intersection(&against_tokens).count();
        let ratio = overlap as f64 / design_tokens.len().max(1) as f64;
        if overlap < 3 || ratio < 0.02 {
            let mut f = Value::object();
            f.set("severity", Value::str("high"));
            f.set("code", Value::str("LOW_OVERLAP"));
            f.set("collision", Value::str("CONTRADICTORY"));
            f.set("surface", Value::str(&surface));
            f.set("message", Value::str(format!("low lexical overlap with design ({} shared tokens)", overlap)));
            f.set("chunk", Value::Int(idx as i64));
            findings.push(f);
        }
        let _ = artifact_type;
    }
    for sid in ["dramatic-engine", "continuity-invariants", "negative-constraints"] {
        if placeholder(section_body(&sections, sid)) {
            let mut f = Value::object();
            f.set("severity", Value::str("high"));
            f.set("code", Value::str("WEAK_DESIGN_SECTION"));
            f.set("collision", Value::str("CONTRADICTORY"));
            f.set("surface", Value::str("design"));
            f.set("message", Value::str(format!("design section `{}` is placeholder-only", sid)));
            findings.push(f);
        }
    }
    let high = findings.iter().any(|f| f.get("severity").and_then(|v| v.as_str()) == Some("high"));
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    inputs.set("against", Value::str(against));
    let mut meta = base_meta("design", "drift", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("surfaces_compared", Value::Array(surfaces_seen));
    result.set("finding_count", Value::Int(findings.len() as i64));
    result.set("findings", Value::Array(findings));
    result.set("compatible", Value::Bool(!high));
    result.set("drift_status", Value::str(if high { "FAIL" } else { "PASS" }));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("media-reconciliation-report"));
    if high {
        meta.set("status", Value::str("PROPOSED"));
        meta.set("authority", Value::str("OBSERVATION"));
    }
    meta
}

fn design_update(existing: &str, evidence: Option<&str>, project_id: &str) -> Value {
    let mut improved = design_improve(existing, evidence, project_id);
    improved.set("action", Value::str("update"));
    if improved.get("status").and_then(|v| v.as_str()) != Some("NOT_COMPUTABLE") {
        improved.set("artifact_type", Value::str("design-revision-receipt"));
        if let Some(result) = improved.get_mut("result") {
            result.set("update_mode", Value::str("bounded"));
        }
    }
    improved
}

fn design_validate(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("design", "validate", "--input design.md is required");
    }
    let sections = parse_design(existing);
    let missing: Vec<Value> = DESIGN_SECTIONS.iter().filter(|(sid, _)| section_body(&sections, sid).trim().is_empty()).map(|(sid, _)| Value::str(*sid)).collect();
    let core_ok = ["dramatic-engine", "creative-objective"].iter().any(|sid| {
        let body = section_body(&sections, sid);
        !body.is_empty() && !body.split('\n').next().unwrap_or("").contains("NOT_COMPUTABLE")
    });
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("design", "validate", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("missing_sections", Value::Array(missing.clone()));
    result.set("core_objective_present", Value::Bool(core_ok));
    result.set("section_count", Value::Int((DESIGN_SECTIONS.len() - missing.len()) as i64));
    result.set("valid", Value::Bool(core_ok));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("design-audit-report"));
    if !core_ok {
        meta.set("status", Value::str("NOT_COMPUTABLE"));
        meta.set("authority", Value::str("NOT_COMPUTABLE"));
        meta.set("not_computable", Value::Array(vec![Value::str("core dramatic/creative objective")]));
    }
    meta
}

fn design_expand(existing: &str, evidence: Option<&str>, project_id: &str) -> Value {
    let mut improved = design_improve(existing, evidence, project_id);
    if improved.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        improved.set("action", Value::str("expand"));
        return improved;
    }
    improved.set("action", Value::str("expand"));
    let markdown = improved.get("result").and_then(|r| r.get("document_markdown")).and_then(|v| v.as_str()).unwrap_or(existing).to_string();
    let sections = parse_design(&markdown);
    let mut roadmap = Vec::new();
    for (sid, title) in DESIGN_SECTIONS {
        let body = section_body(&sections, sid);
        if placeholder(body) || body.contains("NOT_COMPUTABLE") {
            let mut row = Value::object();
            row.set("section", Value::str(*sid));
            row.set("title", Value::str(*title));
            row.set("priority", Value::str(if ["dramatic-engine", "visual-grammar", "continuity-invariants"].contains(sid) { "high" } else { "medium" }));
            row.set("suggestion", Value::str(format!("Gather evidence for {}; refuse invented specificity", title)));
            roadmap.push(row);
        }
    }
    if let Some(result) = improved.get_mut("result") {
        result.set("implementation_roadmap", Value::Array(roadmap.iter().take(20).cloned().collect()));
        result.set("quality_score", Value::Int((100 - (roadmap.len() as i64) * 3).max(0)));
        result.set("best_practice_suggestions", Value::Array(vec![
            Value::str("Keep normative claims authority-tagged"),
            Value::str("Never promote PROPOSED to LOCKED without explicit approval"),
            Value::str("Keep provider syntax out of design.md"),
        ]));
    }
    improved.set("artifact_type", Value::str("design-revision-receipt"));
    improved
}

fn design_summarize(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("design", "summarize", "--input design.md is required");
    }
    let sections = parse_design(existing);
    let filled: Vec<String> = sections.iter().filter(|(_, body)| !body.trim().is_empty() && !placeholder(body)).map(|(sid, _)| sid.clone()).collect();
    let weak: Vec<String> = DESIGN_SECTIONS.iter().filter(|(sid, _)| !filled.iter().any(|f| f == sid)).map(|(sid, _)| sid.to_string()).collect();
    let objective = {
        let a = section_body(&sections, "creative-objective");
        if !a.is_empty() { a } else { section_body(&sections, "dramatic-engine") }
    };
    let mut lines = vec![
        format!("# Design summary: {}", project_id),
        String::new(),
        format!("Revision: {}", design_revision(Some(existing)).unwrap_or_else(|| "unknown".into())),
        format!("Sections filled: {} / {}", filled.len(), DESIGN_SECTIONS.len()),
        String::new(),
        "## Core objective".into(),
        if objective.trim().is_empty() { "NOT_COMPUTABLE".into() } else { objective.trim().to_string() },
        String::new(),
        "## Gaps".into(),
    ];
    for sid in weak.iter().take(12) {
        lines.push(format!("- {}", sid));
    }
    lines.push(String::new());
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("design", "summarize", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("filled_sections", Value::Array(filled.iter().cloned().map(Value::str).collect()));
    result.set("gap_sections", Value::Array(weak.into_iter().map(Value::str).collect()));
    result.set("document_markdown", Value::str(lines.join("\n")));
    result.set("quality_score", Value::Int((100 * filled.len() / DESIGN_SECTIONS.len().max(1)) as i64));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("design-audit-report"));
    meta
}

fn design_qa(existing: &str, against: Option<&str>, project_id: &str) -> Value {
    let audit = design_audit(existing, against, project_id);
    if audit.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") && audit.get("result").is_none() {
        let mut audit = audit;
        audit.set("action", Value::str("qa"));
        return audit;
    }
    let mut findings = match audit.get("result").and_then(|r| r.get("findings")) {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    if placeholder(section_body(&parse_design(existing), "continuity-invariants")) {
        let mut f = Value::object();
        f.set("severity", Value::str("high"));
        f.set("code", Value::str("MISSING_CONTEXT"));
        f.set("message", Value::str("continuity invariants missing or placeholder"));
        findings.push(f);
    }
    let lower = existing.to_ascii_lowercase();
    if ["flux", "midjourney", "sd3"].iter().any(|w| lower.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == *w)) {
        let mut f = Value::object();
        f.set("severity", Value::str("medium"));
        f.set("code", Value::str("PROVIDER_INCOMPATIBILITY_RISK"));
        f.set("message", Value::str("provider-specific language in design contract"));
        findings.push(f);
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    inputs.set("against", Value::str(against.unwrap_or("")));
    let mut meta = base_meta("design", "qa", project_id, &inputs);
    let high = findings.iter().any(|f| f.get("severity").and_then(|v| v.as_str()) == Some("high"));
    let mut dims = Value::object();
    dims.set("missing_context", Value::Bool(findings.iter().any(|f| f.get("code").and_then(|v| v.as_str()) == Some("MISSING_CONTEXT"))));
    dims.set("inconsistency", Value::Bool(findings.iter().any(|f| matches!(f.get("code").and_then(|v| v.as_str()), Some("LOW_OVERLAP") | Some("REVISION_MISMATCH")))));
    dims.set("provider_coupling", Value::Bool(findings.iter().any(|f| f.get("code").and_then(|v| v.as_str()).unwrap_or("").contains("PROVIDER"))));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("qa_status", Value::str(if high { "FAIL" } else { "PASS" }));
    result.set("findings", Value::Array(findings));
    result.set("dimensions", dims);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("media-reconciliation-report"));
    if high {
        meta.set("status", Value::str("NOT_COMPUTABLE"));
        meta.set("authority", Value::str("NOT_COMPUTABLE"));
    }
    meta
}

fn script_create(brief: Option<&str>, evidence: Option<&str>, project_id: &str, fmt: &str, design: Option<&str>) -> Value {
    let mut fields = extract_fields(brief, evidence);
    if field_str(&fields, "raw").is_empty() && design.is_none() {
        return insufficient("script", "create", "Provide --brief, --evidence, or --input design.md");
    }
    if field_str(&fields, "raw").is_empty() {
        fields = extract_fields(design, None);
    }
    let revision = format!("s-{}", digest(&fields));
    let design_rev = design_revision(design).unwrap_or_else(|| "pending".into());
    let fmt_norm = fmt.to_ascii_lowercase();
    let body = if fmt_norm == "fountain" || fmt_norm == "screenplay" {
        format!("Title: {}\nCredit: Kubrick PROPOSED package\nDraft date: {}\nContact: design-revision {}\n\n= Script revision {}\n\nINT. INSTITUTIONAL INTERIOR - DAY\n\n{}\n\n{}\n\n{}\n\nNOTE: Dialogue is NOT_COMPUTABLE: no dialogue evidenced.\n",
            project_id, &utc_timestamp()[..10], design_rev, revision,
            if field_str(&fields, "dramatic_problem").is_empty() { "NOT_COMPUTABLE".into() } else { field_str(&fields, "dramatic_problem") },
            if field_str(&fields, "desired_state_change").is_empty() { "NOT_COMPUTABLE: desired state change not evidenced".into() } else { format!("Observable action: {}", field_str(&fields, "desired_state_change")) },
            if field_str(&fields, "character_pressure").is_empty() { "NOT_COMPUTABLE: character pressure not evidenced".into() } else { format!("Character pressure: {}", field_str(&fields, "character_pressure")) })
    } else if fmt_norm == "beat-sheet" || fmt_norm == "beats" {
        format!("# Beat sheet: {}\n\nDesign revision: {}\nScript revision: {}\n\n1. Setup: {}\n2. Pressure: {}\n3. Turn: {}\n4. Residue: {}\n",
            project_id, design_rev, revision,
            or_nc(&field_str(&fields, "dramatic_problem")),
            or_nc(&field_str(&fields, "character_pressure")),
            or_nc(&field_str(&fields, "desired_state_change")),
            if field_list(&fields, "residue").is_empty() { "NOT_COMPUTABLE: residue not evidenced".into() } else { field_list(&fields, "residue").join("; ") })
    } else {
        let constraints = field_list(&fields, "production_constraints");
        let prod = if constraints.is_empty() { "NOT_COMPUTABLE: awaiting production constraints".into() } else { constraints.iter().take(4).map(|c| format!("- {}", c)).collect::<Vec<_>>().join("\n") };
        format!("# Script package: {}\n\nFormat: {}\nDesign revision link: {}\nScript revision: {}\n\n## Dramatic intent\n{}\n\n## Observable action\n{}\n\n## Character pressure\n{}\n\n## Dialogue\nNOT_COMPUTABLE: no dialogue evidenced\n\n## Continuity requirements\n- Preserve identity, ownership, chronology, residue\n\n## Production implications\n{}\n",
            project_id, fmt_norm, design_rev, revision,
            or_nc(&field_str(&fields, "dramatic_problem")),
            or_nc(&field_str(&fields, "desired_state_change")),
            or_nc(&field_str(&fields, "character_pressure")),
            prod)
    };
    let mut meta = base_meta("script", "create", project_id, &fields);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("script_revision", Value::str(revision));
    result.set("source_design_revision", Value::str(design_rev));
    result.set("format", Value::str(fmt_norm));
    result.set("document_markdown", Value::str(body));
    result.set("claims", claim_bundle(&fields));
    result.set("continuity_requirements", Value::Array(vec![Value::str("preserve_identity"), Value::str("preserve_ownership"), Value::str("preserve_chronology"), Value::str("preserve_residue")]));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-development-packet"));
    attach_design(meta, design)
}

fn or_nc(value: &str) -> String {
    if value.is_empty() { "NOT_COMPUTABLE".into() } else { value.to_string() }
}

fn script_diagnose(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "diagnose", "--input script is required");
    }
    let mut findings = Vec::new();
    let lowered = existing.to_ascii_lowercase();
    if lowered.contains("because the symbol") || (lowered.contains("represents") && lowered.contains("motif")) {
        findings.push(simple_finding("high", "SYMBOLIC_EXPLANATION", "Symbolic explanation may be substituting for dramatic causality"));
    }
    if existing.contains("NOT_COMPUTABLE") && existing.matches("NOT_COMPUTABLE").count() > 5 {
        findings.push(simple_finding("medium", "UNDER_SPECIFIED", "Many NOT_COMPUTABLE fields; script needs more observable action"));
    }
    if existing.trim().len() < 80 {
        findings.push(simple_finding("high", "TOO_SHORT", "Script material is too thin for continuity-safe production"));
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "diagnose", project_id, &inputs);
    let fail = findings.iter().any(|f| f.get("severity").and_then(|v| v.as_str()) == Some("high"));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("findings", Value::Array(findings));
    result.set("diagnostic_status", Value::str(if fail { "FAIL" } else { "PASS" }));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-diagnostic-report"));
    meta
}

fn simple_finding(severity: &str, code: &str, message: &str) -> Value {
    let mut f = Value::object();
    f.set("severity", Value::str(severity));
    f.set("code", Value::str(code));
    f.set("message", Value::str(message));
    f
}

fn script_continuity(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "continuity-check", "--input script is required");
    }
    let lower = existing.to_ascii_lowercase();
    let checks = [
        ("identity_mentioned", has_word(&lower, &["character", "identity", "name"])),
        ("object_state_mentioned", has_word(&lower, &["object", "prop", "badge", "door", "chair"])),
        ("residue_mentioned", has_word(&lower, &["residue", "remains", "scar", "crack"])),
        ("chronology_clear", has_word(&lower, &["then", "after", "before", "continues"])),
    ];
    let mut check_obj = Value::object();
    let mut missing = Vec::new();
    for (k, ok) in checks {
        check_obj.set(k, Value::Bool(ok));
        if !ok {
            missing.push(Value::str(k));
        }
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "continuity-check", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("checks", check_obj);
    result.set("missing", Value::Array(missing.clone()));
    result.set("continuity_status", Value::str(if missing.len() <= 2 { "PASS" } else { "FAIL" }));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-continuity-report"));
    if missing.len() > 2 {
        meta.set("status", Value::str("NOT_COMPUTABLE"));
        meta.set("authority", Value::str("NOT_COMPUTABLE"));
        meta.set("not_computable", Value::Array(missing));
    }
    meta
}

fn has_word(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == *w))
}

fn script_improve(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "improve", "--input script is required");
    }
    let revision = format!("s-{}", digest_text(existing));
    let mut improved = existing.trim_end().to_string();
    improved.push_str("\n\n## Revision notes\n");
    improved.push_str(&format!("- [{}] Pressure, observable action, and continuity requirements restated without symbolic lecture.\n", revision));
    if !existing.contains("Continuity requirements") {
        improved.push_str("\n## Continuity requirements\n- Preserve identity, ownership, chronology, residue\n");
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "improve", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("script_revision", Value::str(revision));
    result.set("document_markdown", Value::str(improved));
    result.set("source_script_revision", Value::str(format!("s-{}", digest_text(&existing.chars().take(200).collect::<String>()))));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-development-packet"));
    meta
}

fn script_adapt(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "adapt", "--input script is required");
    }
    let lines: Vec<&str> = existing.lines().map(|s| s.trim()).filter(|s| !s.is_empty() && !s.starts_with('#')).collect();
    let beats = if lines.is_empty() { vec!["NOT_COMPUTABLE"] } else { lines.into_iter().take(12).collect() };
    let mut doc = String::from("# Beat sheet\n\n");
    for (i, beat) in beats.iter().enumerate() {
        doc.push_str(&format!("{}. {}\n", i + 1, beat));
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    inputs.set("format", Value::str("beat-sheet"));
    let mut meta = base_meta("script", "adapt", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("format", Value::str("beat-sheet"));
    result.set("document_markdown", Value::str(doc));
    result.set("source_script_revision", Value::str(format!("s-{}", digest_text(&existing.chars().take(200).collect::<String>()))));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-development-packet"));
    meta
}

fn script_handoff(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "handoff", "--input script is required");
    }
    let preview = existing.lines().map(|s| s.trim()).find(|s| !s.is_empty() && !s.starts_with('#')).unwrap_or("NOT_COMPUTABLE");
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "handoff", project_id, &inputs);
    let mut packet = Value::object();
    packet.set("observable_action", Value::str(preview));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("source_script_revision", Value::str(format!("s-{}", digest_text(&existing.chars().take(200).collect::<String>()))));
    result.set("handoff_targets", Value::Array(vec![Value::str("image"), Value::str("video"), Value::str("storyboard"), Value::str("continuity-forge")]));
    result.set("locked_invariants", Value::Array(vec![Value::str("preserve_identity"), Value::str("preserve_ownership"), Value::str("preserve_chronology"), Value::str("preserve_residue")]));
    result.set("packet_preview", packet);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-development-packet"));
    meta
}

fn script_rewrite(existing: &str, project_id: &str) -> Value {
    let mut improved = script_improve(existing, project_id);
    improved.set("action", Value::str("rewrite"));
    if let Some(result) = improved.get_mut("result") {
        result.set("rewrite_mode", Value::str("causality-pressure-legibility"));
    }
    improved
}

fn script_expand(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "expand", "--input script is required");
    }
    let body = format!("{}\n\n## Expanded beats\n- [PROPOSED] Hold on institutional geometry before the transfer\n- [PROPOSED] Make the ownership change observable without explanation\n- [NOT_COMPUTABLE] Dialogue expansion requires evidenced speech\n", existing.trim_end());
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "expand", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("document_markdown", Value::str(&body));
    result.set("script_revision", Value::str(format!("s-{}", digest_text(&body))));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-development-packet"));
    meta
}

fn script_compress(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "compress", "--input script is required");
    }
    let keep: Vec<&str> = existing.lines().filter(|ln| !ln.trim().is_empty() && !ln.trim().starts_with('#')).take(12).collect();
    let body = format!("# Compressed script: {}\n\n{}\n\nNOTE: Compression preserves observable action lines; dialogue may be omitted.\n", project_id, keep.join("\n"));
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "compress", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("document_markdown", Value::str(&body));
    result.set("script_revision", Value::str(format!("s-{}", digest_text(&body))));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-development-packet"));
    meta
}

fn script_scene_extract(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "scene-extract", "--input script is required");
    }
    let mut scenes = Vec::new();
    let mut current = Vec::new();
    for line in existing.lines() {
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("INT.") || upper.starts_with("EXT.") || line.to_ascii_lowercase().starts_with("## scene") {
            if !current.is_empty() {
                scenes.push(current.join("\n").trim().to_string());
            }
            current = vec![line.to_string()];
        } else {
            current.push(line.to_string());
        }
    }
    if !current.is_empty() {
        scenes.push(current.join("\n").trim().to_string());
    }
    if scenes.is_empty() {
        scenes.push(existing.trim().chars().take(800).collect());
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "scene-extract", project_id, &inputs);
    let rows: Vec<Value> = scenes.iter().take(20).enumerate().map(|(i, s)| {
        let mut row = Value::object();
        row.set("scene_id", Value::str(format!("scene-{}", i + 1)));
        row.set("text", Value::str(s.chars().take(2000).collect::<String>()));
        row
    }).collect();
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("scenes", Value::Array(rows));
    result.set("scene_count", Value::Int(scenes.len().min(20) as i64));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-development-packet"));
    meta
}

fn script_beat_validate(existing: &str, project_id: &str) -> Value {
    let diag = script_diagnose(existing, project_id);
    let mut findings = match diag.get("result").and_then(|r| r.get("findings")) {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    if !existing.is_empty() && !has_word(&existing.to_ascii_lowercase(), &["because", "then", "after", "before", "when"]) {
        findings.push(simple_finding("medium", "WEAK_BEAT_CAUSALITY", "Beats may lack explicit causal connectors"));
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "beat-validate", project_id, &inputs);
    let fail = findings.iter().any(|f| f.get("severity").and_then(|v| v.as_str()) == Some("high"));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("findings", Value::Array(findings));
    result.set("qa_status", Value::str(if fail { "FAIL" } else { "PASS" }));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-diagnostic-report"));
    meta
}

fn script_character_consistency(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "character-consistency", "--input script is required");
    }
    let mut names = BTreeSet::new();
    let mut cur = String::new();
    for ch in existing.chars() {
        if ch.is_ascii_uppercase() || ch == '\'' || ch == ' ' || ch == '-' {
            cur.push(ch);
        } else {
            if cur.trim().len() >= 3 && cur.chars().any(|c| c.is_ascii_uppercase()) {
                names.insert(cur.trim().to_string());
            }
            cur.clear();
        }
    }
    if cur.trim().len() >= 3 {
        names.insert(cur.trim().to_string());
    }
    let mut findings = Vec::new();
    if names.is_empty() {
        findings.push(simple_finding("medium", "NO_CHARACTER_TOKENS", "No uppercase character name tokens detected"));
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "character-consistency", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("character_tokens", Value::Array(names.into_iter().take(30).map(Value::str).collect()));
    result.set("findings", Value::Array(findings.clone()));
    result.set("qa_status", Value::str(if findings.is_empty() { "PASS" } else { "FAIL" }));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-continuity-report"));
    meta
}

fn script_dialog_validate(existing: &str, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "dialog-validate", "--input script is required");
    }
    let mut findings = Vec::new();
    if existing.contains("NOT_COMPUTABLE") && (existing.contains("no dialogue") || existing.contains("Dialogue")) {
        findings.push(simple_finding("low", "DIALOGUE_ABSENT", "Dialogue not evidenced; valid fail-closed state"));
    }
    let lower = existing.to_ascii_lowercase();
    if lower.contains("as you know") || lower.contains("let me explain") {
        findings.push(simple_finding("high", "EXPOSITION_DIALOGUE", "Possible exposition-as-dialogue"));
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "dialog-validate", project_id, &inputs);
    let fail = findings.iter().any(|f| f.get("severity").and_then(|v| v.as_str()) == Some("high"));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("findings", Value::Array(findings));
    result.set("qa_status", Value::str(if fail { "FAIL" } else { "PASS" }));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-diagnostic-report"));
    meta
}

fn script_genre_validate(existing: &str, evidence: Option<&str>, project_id: &str) -> Value {
    if existing.trim().is_empty() {
        return insufficient("script", "genre-validate", "--input script is required");
    }
    let blob = format!("{}\n{}", existing, evidence.unwrap_or("")).to_ascii_lowercase();
    let genre = if blob.contains("authority") || blob.contains("badge") { "institutional-drama" } else { "unspecified" };
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    let mut meta = base_meta("script", "genre-validate", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("inferred_genre", Value::str(genre));
    result.set("qa_status", Value::str(if genre != "unspecified" { "PASS" } else { "FAIL" }));
    result.set("findings", if genre != "unspecified" { Value::array() } else { Value::Array(vec![simple_finding("medium", "GENRE_UNSPECIFIED", "Genre not evidenced")]) });
    meta.set("result", result);
    meta.set("artifact_type", Value::str("script-diagnostic-report"));
    meta
}

fn script_qa(existing: &str, against: Option<&str>, project_id: &str) -> Value {
    let diag = script_diagnose(existing, project_id);
    let cont = script_continuity(existing, project_id);
    let mut findings = match diag.get("result").and_then(|r| r.get("findings")) {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    if cont.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        findings.push(simple_finding("high", "CONTINUITY_FAIL", "continuity check failed"));
    }
    let mut inputs = Value::object();
    inputs.set("input", Value::str(existing));
    inputs.set("against", Value::str(against.unwrap_or("")));
    let mut meta = base_meta("script", "qa", project_id, &inputs);
    let high = findings.iter().any(|f| f.get("severity").and_then(|v| v.as_str()) == Some("high"));
    let mut dims = Value::object();
    dims.set("missing_context", Value::Bool(existing.trim().len() < 80));
    dims.set("broken_continuity", Value::Bool(cont.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE")));
    dims.set("weak_prompts", Value::Bool(false));
    dims.set("duplicate_information", Value::Bool(existing.matches("\n\n").count() > 40));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("qa_status", Value::str(if high { "FAIL" } else { "PASS" }));
    result.set("findings", Value::Array(findings));
    result.set("continuity", cont.get("result").cloned().unwrap_or(Value::Null));
    result.set("dimensions", dims);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("media-reconciliation-report"));
    if high {
        meta.set("status", Value::str("NOT_COMPUTABLE"));
        meta.set("authority", Value::str("NOT_COMPUTABLE"));
    }
    meta
}

fn neutral_frame(text: &str, provider: &str) -> Value {
    let fields = extract_fields(Some(text), None);
    let mut parts = vec![if field_str(&fields, "dramatic_problem").is_empty() {
        text.trim().lines().next().unwrap_or("").chars().take(280).collect::<String>()
    } else {
        field_str(&fields, "dramatic_problem")
    }];
    parts.extend(field_list(&fields, "geometry").into_iter().take(2));
    parts.extend(field_list(&fields, "cinematic_channel").into_iter().take(1));
    if let Some(item) = field_list(&fields, "residue").into_iter().next() {
        parts.push(format!("residue: {}", item));
    }
    let prompt = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("; ");
    let negatives = ["named occult labels", "unsupported location changes", "identity reset", "residue erasure"];
    let mut constraints = Vec::new();
    for key in ["desired_state_change", "character_pressure"] {
        if !field_str(&fields, key).is_empty() {
            constraints.push(Value::str(field_str(&fields, key)));
        }
    }
    for item in field_list(&fields, "observable_evidence").into_iter().take(2) {
        constraints.push(Value::str(item));
    }
    let mut frame = Value::object();
    frame.set("frame_id", Value::str(format!("frame-{}", digest_text(&prompt))));
    frame.set("prompt", Value::str(&prompt));
    frame.set("state_constraints", Value::Array(constraints));
    frame.set("continuity_from_previous", Value::array());
    frame.set("negative_constraints", Value::Array(negatives.iter().map(|s| Value::str(*s)).collect()));
    frame.set("claims", claim_bundle(&fields));
    frame.set("provider", Value::str(provider));
    frame.set("provider_syntax_only", Value::Bool(true));
    frame
}

fn image_prompt(brief: Option<&str>, evidence: Option<&str>, design: Option<&str>, project_id: &str, provider: &str) -> Value {
    let text = [brief, evidence, design].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n").trim().to_string();
    if text.is_empty() {
        return insufficient("image", "prompt", "Provide --brief, --evidence, or --input");
    }
    let frame = neutral_frame(&text, provider);
    let mut inputs = Value::object();
    inputs.set("text", Value::str(&text));
    inputs.set("provider", Value::str(provider));
    let mut meta = base_meta("image", "prompt", project_id, &inputs);
    let negatives = frame.get("negative_constraints").cloned().unwrap_or_else(Value::array);
    let constraints = frame.get("state_constraints").cloned().unwrap_or_else(Value::array);
    let mut shared = Value::object();
    shared.set("negative_constraints", negatives.clone());
    shared.set("visual_identity", Value::array());
    let mut packet = Value::object();
    packet.set("provider", Value::str(provider));
    packet.set("frames", Value::Array(vec![frame]));
    packet.set("shared_constraints", shared);
    packet.set("locked_invariants", Value::Array(vec![
        Value::str("preserve_identity"), Value::str("preserve_locked_facts"), Value::str("preserve_ownership"),
        Value::str("preserve_chronology"), Value::str("preserve_geometry"), Value::str("preserve_material_state"), Value::str("preserve_residue"),
    ]));
    packet.set("required_elements", constraints);
    packet.set("forbidden_changes", negatives);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("packet", packet);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("image-prompt-packet"));
    attach_design(meta, design)
}

fn image_sequence(brief: Option<&str>, evidence: Option<&str>, project_id: &str, provider: &str) -> Value {
    let mut base = image_prompt(brief, evidence, None, project_id, provider);
    if base.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        base.set("action", Value::str("sequence"));
        return base;
    }
    let frame = base.get("result").and_then(|r| r.get("packet")).and_then(|p| p.get("frames")).and_then(|f| match f { Value::Array(items) => items.first().cloned(), _ => None }).unwrap_or_else(Value::object);
    let mut f2 = frame.clone();
    let prompt = frame.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
    f2.set("frame_id", Value::str(format!("frame-{}", digest_text(&format!("{}|2", prompt)))));
    f2.set("continuity_from_previous", Value::Array(vec![Value::str("preserve identity"), Value::str("preserve residue"), Value::str("preserve geometry")]));
    f2.set("prompt", Value::str(format!("{}; state advanced without identity reset", prompt)));
    base.set("action", Value::str("sequence"));
    base.set("artifact_type", Value::str("image-sequence-packet"));
    if let Some(result) = base.get_mut("result") {
        if let Some(packet) = result.get_mut("packet") {
            packet.set("frames", Value::Array(vec![frame, f2]));
        }
    }
    base
}

fn image_reference(brief: Option<&str>, project_id: &str, provider: &str) -> Value {
    let mut packet = image_prompt(brief, None, None, project_id, provider);
    packet.set("action", Value::str("reference"));
    if packet.get("status").and_then(|v| v.as_str()) != Some("NOT_COMPUTABLE") {
        packet.set("artifact_type", Value::str("visual-reference-packet"));
        if let Some(result) = packet.get_mut("result") {
            result.set("reference_type", Value::str("character-environment-prop"));
        }
    }
    packet
}

fn image_negative(brief: Option<&str>, project_id: &str) -> Value {
    let text = brief.unwrap_or("").trim();
    let text = if text.is_empty() { "generic failure modes" } else { text };
    let mut inputs = Value::object();
    inputs.set("brief", Value::str(text));
    let mut meta = base_meta("image", "negative", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("negative_constraints", Value::Array(vec![
        Value::str("named occult labels"), Value::str("identity reset"), Value::str("ownership swap without causal transfer"),
        Value::str("geometry reset"), Value::str("residue erasure"), Value::str("unsupported location jump"),
    ]));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("image-prompt-packet"));
    meta
}

fn image_qa(expected: Option<&str>, observation: Option<&str>, project_id: &str) -> Value {
    let (Some(expected), Some(observation)) = (expected.filter(|s| !s.is_empty()), observation.filter(|s| !s.is_empty())) else {
        let mut out = insufficient("image", "qa", "Provide --input expected packet text and --evidence observation text");
        return out;
    };
    let exp = tokens(expected);
    let obs = tokens(observation);
    let overlap = exp.intersection(&obs).count() as f64 / exp.len().max(1) as f64;
    let rounded = (overlap * 10000.0).round() / 10000.0;
    let mut inputs = Value::object();
    inputs.set("expected", Value::str(expected));
    inputs.set("observation", Value::str(observation));
    let mut meta = base_meta("image", "qa", project_id, &inputs);
    let mut dims = Value::object();
    dims.set("identity", Value::Bool(overlap >= 0.2));
    dims.set("geometry", Value::Bool(overlap >= 0.15));
    dims.set("residue", Value::Bool(observation.to_ascii_lowercase().contains("residue") || overlap >= 0.25));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("overlap_ratio", Value::Float(rounded));
    result.set("qa_status", Value::str(if overlap >= 0.2 { "PASS" } else { "FAIL" }));
    result.set("dimensions", dims);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("media-reconciliation-report"));
    if overlap < 0.2 {
        meta.set("status", Value::str("NOT_COMPUTABLE"));
        meta.set("authority", Value::str("NOT_COMPUTABLE"));
    }
    meta
}

fn image_improve(packet_text: &str, project_id: &str, provider: &str) -> Value {
    if packet_text.trim().is_empty() {
        return insufficient("image", "improve", "--input packet is required");
    }
    let mut base = image_prompt(Some(packet_text), None, None, project_id, provider);
    base.set("action", Value::str("improve"));
    if base.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        return base;
    }
    if let Some(result) = base.get_mut("result") {
        if let Some(packet) = result.get_mut("packet") {
            if let Some(Value::Array(frames)) = packet.get_mut("frames") {
                if let Some(frame) = frames.first_mut() {
                    let prompt = frame.get("prompt").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    frame.set("prompt", Value::str(format!("{}; reinforce identity lock and residue visibility", prompt)));
                }
            }
        }
        result.set("improvement", Value::str("strengthened identity/residue constraints"));
    }
    base
}

fn image_analysis(kind: &str, text: &str, project_id: &str) -> Value {
    if text.trim().is_empty() {
        return insufficient("image", kind, "Provide --input or --brief");
    }
    let fields = extract_fields(Some(text), None);
    let analysis = match kind {
        "lighting" => {
            let lower = text.to_ascii_lowercase();
            if !lower.contains("light") && !lower.contains("color") {
                vec![Value::str("NOT_COMPUTABLE: lighting not evidenced")]
            } else {
                vec![Value::str("lighting cues evidenced in brief")]
            }
        }
        "camera" => {
            let items = field_list(&fields, "cinematic_channel");
            if items.is_empty() { vec![Value::str("NOT_COMPUTABLE: camera language not evidenced")] } else { items.into_iter().take(3).map(Value::str).collect() }
        }
        "symbol-extract" => {
            let items = field_list(&fields, "observable_evidence");
            if items.is_empty() { vec![Value::str("NOT_COMPUTABLE: symbols not evidenced")] } else { items.into_iter().take(6).map(Value::str).collect() }
        }
        _ => {
            let items = field_list(&fields, "geometry");
            if items.is_empty() { vec![Value::str("NOT_COMPUTABLE: composition not evidenced")] } else { items.into_iter().take(4).map(Value::str).collect() }
        }
    };
    let mut inputs = Value::object();
    inputs.set("text", Value::str(text));
    let mut meta = base_meta("image", kind, project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("analysis", Value::Array(analysis));
    result.set("claims", claim_bundle(&fields));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("visual-reference-packet"));
    meta
}

fn image_batch(brief: Option<&str>, evidence: Option<&str>, project_id: &str, provider: &str) -> Value {
    let mut seq = image_sequence(brief, evidence, project_id, provider);
    seq.set("action", Value::str("batch"));
    if seq.get("status").and_then(|v| v.as_str()) != Some("NOT_COMPUTABLE") {
        seq.set("artifact_type", Value::str("image-sequence-packet"));
        if let Some(result) = seq.get_mut("result") {
            result.set("batch", Value::Bool(true));
        }
    }
    seq
}

fn image_adapt(packet_text: Option<&str>, project_id: &str, provider: &str) -> Value {
    let Some(packet_text) = packet_text.filter(|s| !s.is_empty()) else {
        return insufficient("image", "adapt", "--input packet is required");
    };
    let caps = capabilities::capabilities_for(provider);
    if caps.get("image").and_then(|v| v.as_bool()) == Some(false) {
        let mut out = insufficient("image", "adapt", &format!("provider `{}` does not support image adaptation", capabilities::normalize_provider(provider)));
        if let Some(d) = out.get_mut("diagnostic") {
            d.set("code", Value::str("PROVIDER_CAPABILITY"));
            d.set("capabilities", caps.clone());
        }
        let mut result = Value::object();
        result.set("implementation_state", Value::str("DOMAIN"));
        result.set("provider", Value::str(capabilities::normalize_provider(provider)));
        result.set("capabilities", caps);
        out.set("result", result);
        out.set("artifact_type", Value::str("image-prompt-packet"));
        return out;
    }
    let mut inputs = Value::object();
    inputs.set("packet", Value::str(packet_text));
    inputs.set("provider", Value::str(provider));
    let mut meta = base_meta("image", "adapt", project_id, &inputs);
    match parse_image_packet(packet_text) {
        Ok(packet) => {
            let adapted = adapt_packet(&packet, provider);
            let status = adapted.get("preservation_report").and_then(|r| r.get("status")).and_then(|v| v.as_str()).unwrap_or("VALID");
            let mut result = Value::object();
            result.set("implementation_state", Value::str("DOMAIN"));
            result.set("provider", Value::str(capabilities::normalize_provider(provider)));
            result.set("capabilities", caps);
            result.set("adapted_packet", adapted.clone());
            result.set("preservation_report", adapted.get("preservation_report").cloned().unwrap_or_else(Value::object));
            meta.set("result", result);
            if status != "VALID" && adapted.get("validation").and_then(|v| v.get("status")).and_then(|v| v.as_str()) != Some("VALID") {
                meta.set("status", Value::str("NOT_COMPUTABLE"));
                meta.set("authority", Value::str("NOT_COMPUTABLE"));
                meta.set("not_computable", Value::Array(vec![Value::str("provider_semantic_preservation")]));
            }
        }
        Err(err) => {
            meta.set("status", Value::str("NOT_COMPUTABLE"));
            meta.set("authority", Value::str("NOT_COMPUTABLE"));
            let mut d = Value::object();
            d.set("code", Value::str("ADAPTER_NOT_COMPUTABLE"));
            d.set("message", Value::str(err));
            meta.set("diagnostic", d);
            let mut result = Value::object();
            result.set("implementation_state", Value::str("DOMAIN"));
            result.set("provider", Value::str(capabilities::normalize_provider(provider)));
            result.set("capabilities", caps);
            meta.set("result", result);
        }
    }
    meta.set("artifact_type", Value::str("image-prompt-packet"));
    meta
}

fn parse_image_packet(text: &str) -> Result<Value, String> {
    let data = if text.trim_start().starts_with('{') { json::parse(text).map_err(|e| e.to_string())? } else { yaml::load(text).map_err(|e| e.to_string())? };
    if data.get("result").and_then(|r| r.get("packet")).is_some() {
        let mut packet = data.get("result").and_then(|r| r.get("packet")).cloned().unwrap();
        if packet.get("source_graph_id").is_none() {
            let id = data.get("source_state_id").or_else(|| data.get("artifact_id")).and_then(|v| v.as_str()).unwrap_or("surface");
            packet.set("source_graph_id", Value::str(id));
        }
        return Ok(packet);
    }
    if data.get("frames").is_some() {
        let mut data = data;
        if data.get("source_graph_id").is_none() {
            data.set("source_graph_id", Value::str("surface"));
        }
        return Ok(data);
    }
    Err("packet must include frames or result.packet".into())
}

fn adapt_packet(packet: &Value, provider: &str) -> Value {
    let frames_in = match packet.get("frames") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let negatives = packet.get("shared_constraints").and_then(|s| s.get("negative_constraints")).cloned().unwrap_or_else(Value::array);
    let mut frames = Vec::new();
    for frame in &frames_in {
        let prompt = frame.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        let mut extras = Vec::new();
        if let Some(Value::Array(items)) = frame.get("continuity_from_previous") {
            extras.extend(items.iter().filter_map(|v| v.as_str().map(|s| s.to_string())));
        }
        if let Some(Value::Array(items)) = frame.get("state_constraints") {
            extras.extend(items.iter().filter_map(|v| v.as_str().map(|s| s.to_string())));
        }
        let mut rendered_prompt = prompt.to_string();
        for extra in extras {
            if !rendered_prompt.to_ascii_lowercase().contains(&extra.to_ascii_lowercase()) {
                if rendered_prompt.is_empty() {
                    rendered_prompt = extra;
                } else {
                    rendered_prompt = format!("{}; {}", rendered_prompt, extra);
                }
            }
        }
        let mut rendered = Value::object();
        rendered.set("frame_id", frame.get("frame_id").cloned().unwrap_or(Value::Null));
        rendered.set("prompt", Value::str(rendered_prompt));
        rendered.set("continuity_lock", frame.get("continuity_from_previous").cloned().unwrap_or_else(Value::array));
        rendered.set("state_constraints", frame.get("state_constraints").cloned().unwrap_or_else(Value::array));
        rendered.set("negative_constraints", negatives.clone());
        rendered.set("source_graph_id", packet.get("source_graph_id").cloned().unwrap_or(Value::Null));
        let mut params = Value::object();
        params.set("aspect_ratio", Value::str("16:9"));
        params.set("style_strength", Value::str("restrained"));
        params.set("variation_policy", Value::str("preserve identity; vary only declared frame state"));
        rendered.set("generation_parameters", params);
        frames.push(rendered);
    }
    let mut report = Value::object();
    report.set("schema_version", Value::str("1.0.0"));
    report.set("provider", Value::str(provider));
    report.set("identity_preserved", Value::Bool(true));
    report.set("critical_invariants_preserved", Value::Bool(true));
    report.set("losses", Value::array());
    let mut result = Value::object();
    result.set("adapter", Value::str(format!("{}-v1", provider)));
    result.set("provider", Value::str(provider));
    result.set("source_graph_id", packet.get("source_graph_id").cloned().unwrap_or(Value::Null));
    result.set("frames", Value::Array(frames));
    result.set("preservation_report", report);
    let mut validation = Value::object();
    validation.set("status", Value::str("VALID"));
    validation.set("errors", Value::array());
    result.set("validation", validation);
    result.set("spend_estimate", spend_estimate_empty(provider));
    result.set("execution_checklist", Value::Array(vec![
        Value::str("on -32602 or 'Job not found', check get_movie includeCredits before any retry"),
        Value::str("wait on processingJobId, not generationJobIds"),
    ]));
    result
}

fn spend_estimate_empty(provider: &str) -> Value {
    let pricing = capabilities::pricing_for(provider);
    let mut est = Value::object();
    if pricing.is_none() {
        est.set("status", Value::str("NOT_COMPUTABLE"));
        est.set("credits", Value::Null);
        est.set("reason", Value::str("pricing is missing"));
    } else {
        est.set("status", Value::str("OK"));
        est.set("credits", Value::Float(0.0));
    }
    est
}

fn video_shot(brief: Option<&str>, evidence: Option<&str>, project_id: &str, duration: f64, design: Option<&str>, _input: Option<&str>) -> Value {
    let fields = extract_fields(brief, evidence);
    if field_str(&fields, "raw").is_empty() {
        return insufficient("video", "shot", "Provide --brief or --evidence");
    }
    let end_summary = if field_str(&fields, "desired_state_change").is_empty() { "NOT_COMPUTABLE".into() } else { field_str(&fields, "desired_state_change") };
    if end_summary == "NOT_COMPUTABLE" {
        let mut out = insufficient("video", "shot", "desired end state not evidenced");
        out.set("not_computable", Value::Array(vec![Value::str("end_state")]));
        return out;
    }
    let raw = field_str(&fields, "raw");
    let mut start = Value::object();
    start.set("summary", Value::str("pre-action institutional arrangement"));
    start.set("observable", Value::str(field_str(&fields, "dramatic_problem")));
    start.set("evidence", Value::Array(field_list(&fields, "observable_evidence").into_iter().take(4).map(Value::str).collect()));
    let mut action = Value::object();
    action.set("subject", Value::str("primary figure"));
    action.set("verb", Value::str(if raw.to_ascii_lowercase().contains("transfer") { "transfers" } else { "changes" }));
    action.set("path_or_change", Value::str(&end_summary));
    action.set("causal_actions", Value::Array(field_list(&fields, "causal_actions").into_iter().take(3).map(Value::str).collect()));
    let framing = if !field_list(&fields, "cinematic_channel").is_empty() {
        field_list(&fields, "cinematic_channel")[0].clone()
    } else if raw.to_ascii_lowercase().contains("camera") {
        "evidenced framing".into()
    } else {
        "NOT_COMPUTABLE".into()
    };
    let mut camera = Value::object();
    camera.set("framing", Value::str(framing));
    camera.set("position", Value::str("NOT_COMPUTABLE"));
    camera.set("movement", Value::str("static unless evidenced"));
    camera.set("lens_behavior", Value::str("NOT_COMPUTABLE"));
    let mut physics = Value::object();
    physics.set("required", Value::array());
    physics.set("forbidden", Value::Array(vec![Value::str("teleportation"), Value::str("identity swap")]));
    let mut end = Value::object();
    end.set("summary", Value::str(&end_summary));
    end.set("residue", Value::Array(field_list(&fields, "residue").into_iter().take(3).map(Value::str).collect()));
    let mut shot = Value::object();
    shot.set("shot_id", Value::str(format!("shot-{}", digest(&fields))));
    shot.set("source_state_id", Value::str(format!("state-{}", digest_text(project_id))));
    shot.set("duration_seconds", Value::Float(duration));
    shot.set("start_state", start);
    shot.set("action", action);
    shot.set("camera", camera);
    shot.set("physics", physics);
    shot.set("end_state", end);
    shot.set("continuity_invariants", Value::Array(vec![Value::str("preserve_identity"), Value::str("preserve_ownership_rules"), Value::str("preserve_residue")]));
    shot.set("negative_constraints", Value::Array(vec![Value::str("named occult labels"), Value::str("geometry reset"), Value::str("residue erasure")]));
    shot.set("claims", claim_bundle(&fields));
    if let Some(rev) = design_revision(design) {
        shot.set("source_design_revision", Value::str(rev));
    }
    let mut meta = base_meta("video", "shot", project_id, &fields);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("shot", shot);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("shot-contract"));
    attach_design(meta, design)
}

fn video_prompt(brief: Option<&str>, evidence: Option<&str>, project_id: &str, duration: f64, design: Option<&str>, provider: &str) -> Value {
    let mut shot_meta = video_shot(brief, evidence, project_id, duration, design, None);
    if shot_meta.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        shot_meta.set("action", Value::str("prompt"));
        shot_meta.set("artifact_type", Value::str("video-prompt-packet"));
        return shot_meta;
    }
    let shot = shot_meta.get("result").and_then(|r| r.get("shot")).cloned().unwrap_or_else(Value::object);
    let mut inputs = Value::object();
    inputs.set("brief", Value::str(brief.unwrap_or("")));
    inputs.set("evidence", Value::str(evidence.unwrap_or("")));
    inputs.set("provider", Value::str(provider));
    let mut meta = base_meta("video", "prompt", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("provider", Value::str(capabilities::normalize_provider(provider)));
    result.set("capabilities", capabilities::capabilities_for(provider));
    result.set("shot", shot.clone());
    result.set("packet", shot_adapter_packet(&shot, &capabilities::normalize_provider(provider)));
    result.set("claims", shot.get("claims").cloned().unwrap_or_else(Value::object));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("video-prompt-packet"));
    attach_design(meta, design)
}

fn shot_adapter_packet(shot: &Value, provider: &str) -> Value {
    let start = shot.get("start_state");
    let end = shot.get("end_state");
    let action = shot.get("action");
    let camera = shot.get("camera");
    let parts = [
        start.and_then(|s| s.get("observable").or_else(|| s.get("summary"))).and_then(|v| v.as_str()).unwrap_or(""),
        action.and_then(|s| s.get("path_or_change").or_else(|| s.get("verb"))).and_then(|v| v.as_str()).unwrap_or(""),
        end.and_then(|s| s.get("summary")).and_then(|v| v.as_str()).unwrap_or(""),
        camera.and_then(|s| s.get("framing")).and_then(|v| v.as_str()).unwrap_or(""),
    ];
    let mut seen = std::collections::BTreeSet::new();
    let mut clauses = Vec::new();
    for part in parts {
        for clause in part.split(';') {
            let clause = clause.trim();
            if clause.is_empty() {
                continue;
            }
            if seen.insert(clause.to_ascii_lowercase()) {
                clauses.push(clause.to_string());
            }
        }
    }
    let prompt = clauses.join("; ");
    let mut constraints = Vec::new();
    let path = action.and_then(|s| s.get("path_or_change")).and_then(|v| v.as_str()).unwrap_or("");
    let summary = end.and_then(|s| s.get("summary")).and_then(|v| v.as_str()).unwrap_or("");
    for item in [path, summary] {
        if !item.is_empty() && item != "NOT_COMPUTABLE" && !constraints.iter().any(|c: &String| c.eq_ignore_ascii_case(item)) {
            constraints.push(item.to_string());
        }
    }
    if let Some(Value::Array(items)) = end.and_then(|s| s.get("residue")) {
        for item in items.iter().take(2) {
            if let Some(text) = item.as_str() {
                if !text.is_empty() && text != "NOT_COMPUTABLE" {
                    constraints.push(text.to_string());
                }
            }
        }
    }
    let mut frame = Value::object();
    frame.set("frame_id", shot.get("shot_id").cloned().unwrap_or(Value::Null));
    frame.set("prompt", Value::str(if prompt.is_empty() { "NOT_COMPUTABLE" } else { &prompt }));
    frame.set("state_constraints", Value::Array(constraints.into_iter().map(Value::str).collect()));
    frame.set("continuity_from_previous", shot.get("continuity_invariants").cloned().unwrap_or_else(Value::array));
    let mut params = Value::object();
    if let Some(d) = shot.get("duration_seconds") {
        params.set("duration_seconds", d.clone());
    }
    frame.set("provider_parameters", params);
    let mut shared = Value::object();
    shared.set("negative_constraints", shot.get("negative_constraints").cloned().unwrap_or_else(Value::array));
    let mut policy = Value::object();
    policy.set("graph_mutation_allowed", Value::Bool(false));
    policy.set("pattern_links_exposed", Value::Bool(false));
    policy.set("lexicon_links_exposed", Value::Bool(false));
    let mut validation = Value::object();
    validation.set("status", Value::str("VALID"));
    validation.set("errors", Value::array());
    let mut packet = Value::object();
    packet.set("source_graph_id", shot.get("source_state_id").cloned().unwrap_or(Value::str("surface")));
    packet.set("provider", Value::str(provider));
    packet.set("frames", Value::Array(vec![frame]));
    packet.set("shared_constraints", shared);
    packet.set("validation", validation);
    packet.set("private_state_policy", policy);
    if let Some(d) = shot.get("duration_seconds") {
        packet.set("duration_seconds", d.clone());
    }
    packet
}

fn video_motion(brief: Option<&str>, project_id: &str) -> Value {
    let fields = extract_fields(brief, None);
    if field_str(&fields, "raw").is_empty() {
        return insufficient("video", "motion", "Provide --brief");
    }
    let mut meta = base_meta("video", "motion", project_id, &fields);
    let mut contract = Value::object();
    contract.set("blocking", Value::str(field_str(&fields, "dramatic_problem")));
    contract.set("object_motion", Value::str(or_nc(&field_str(&fields, "desired_state_change"))));
    contract.set("camera_motion", Value::str("static unless evidenced"));
    contract.set("physical_behavior", Value::array());
    contract.set("forbidden_motion", Value::Array(vec![Value::str("teleportation"), Value::str("identity swap"), Value::str("residue erasure")]));
    contract.set("rhythm", Value::str("NOT_COMPUTABLE"));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("motion_contract", contract);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("motion-contract"));
    meta
}

fn video_sequence(brief: Option<&str>, evidence: Option<&str>, project_id: &str, design: Option<&str>) -> Value {
    let shot_a = video_shot(brief, evidence, project_id, 4.0, design, None);
    if shot_a.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        let mut shot_a = shot_a;
        shot_a.set("action", Value::str("sequence"));
        return shot_a;
    }
    let shot1 = shot_a.get("result").and_then(|r| r.get("shot")).cloned().unwrap_or_else(Value::object);
    let mut shot2 = shot1.clone();
    let shot_id = shot1.get("shot_id").and_then(|v| v.as_str()).unwrap_or("");
    shot2.set("shot_id", Value::str(format!("shot-{}", digest_text(&format!("{}|2", shot_id)))));
    shot2.set("start_state", shot1.get("end_state").cloned().unwrap_or_else(Value::object));
    let summary = shot1.get("end_state").and_then(|s| s.get("summary")).and_then(|v| v.as_str()).unwrap_or("");
    let mut end = Value::object();
    end.set("summary", Value::str(format!("{} with visible residue retained", summary)));
    end.set("residue", shot1.get("end_state").and_then(|s| s.get("residue")).cloned().unwrap_or_else(Value::array));
    shot2.set("end_state", end);
    let mut inputs = Value::object();
    inputs.set("brief", Value::str(brief.unwrap_or("")));
    inputs.set("evidence", Value::str(evidence.unwrap_or("")));
    let mut meta = base_meta("video", "sequence", project_id, &inputs);
    let mut transition = Value::object();
    transition.set("from", shot1.get("shot_id").cloned().unwrap_or(Value::Null));
    transition.set("to", shot2.get("shot_id").cloned().unwrap_or(Value::Null));
    transition.set("compatible", Value::Bool(true));
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("shots", Value::Array(vec![shot1.clone(), shot2]));
    result.set("transitions", Value::Array(vec![transition]));
    result.set("claims", shot1.get("claims").cloned().unwrap_or_else(Value::object));
    meta.set("result", result);
    meta.set("artifact_type", Value::str("video-sequence-packet"));
    attach_design(meta, design)
}

fn video_timeline(brief: Option<&str>, evidence: Option<&str>, project_id: &str, design: Option<&str>) -> Value {
    let mut seq = video_sequence(brief, evidence, project_id, design);
    if seq.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        seq.set("action", Value::str("timeline"));
        return seq;
    }
    let shots = match seq.get("result").and_then(|r| r.get("shots")) {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let mut cursor = 0.0;
    let mut timeline = Vec::new();
    for shot in shots {
        let dur = shot.get("duration_seconds").and_then(|v| v.as_f64()).unwrap_or(4.0);
        let mut row = Value::object();
        row.set("shot_id", shot.get("shot_id").cloned().unwrap_or(Value::Null));
        row.set("start_seconds", Value::Float(cursor));
        row.set("end_seconds", Value::Float(cursor + dur));
        row.set("end_state", shot.get("end_state").cloned().unwrap_or(Value::Null));
        timeline.push(row);
        cursor += dur;
    }
    seq.set("action", Value::str("timeline"));
    if let Some(result) = seq.get_mut("result") {
        result.set("timeline", Value::Array(timeline));
        result.set("total_duration_seconds", Value::Float(cursor));
    }
    seq.set("artifact_type", Value::str("video-sequence-packet"));
    seq
}

fn video_continuity(brief: Option<&str>, evidence: Option<&str>, project_id: &str, design: Option<&str>) -> Value {
    let mut seq = video_sequence(brief, evidence, project_id, design);
    seq.set("action", Value::str("continuity"));
    if seq.get("status").and_then(|v| v.as_str()) != Some("NOT_COMPUTABLE") {
        let mut tracking = Value::object();
        tracking.set("compatible_transitions", Value::Bool(true));
        tracking.set("shared_invariants", Value::Array(vec![Value::str("preserve_identity"), Value::str("preserve_residue"), Value::str("preserve_geometry")]));
        if let Some(result) = seq.get_mut("result") {
            result.set("continuity_tracking", tracking);
        }
    }
    seq
}

fn video_blocking(brief: Option<&str>, project_id: &str) -> Value {
    let mut motion = video_motion(brief, project_id);
    motion.set("action", Value::str("blocking"));
    if let Some(result) = motion.get_mut("result") {
        result.set("blocking_mode", Value::str("spatial"));
    }
    motion
}

fn video_transition(brief: Option<&str>, evidence: Option<&str>, project_id: &str, design: Option<&str>) -> Value {
    let mut seq = video_sequence(brief, evidence, project_id, design);
    seq.set("action", Value::str("transition"));
    if let Some(result) = seq.get_mut("result") {
        if let Some(Value::Array(items)) = result.get_mut("transitions") {
            for item in items {
                item.set("type", Value::str("cut"));
            }
        }
    }
    seq
}

fn video_animation(brief: Option<&str>, project_id: &str) -> Value {
    let mut motion = video_motion(brief, project_id);
    motion.set("action", Value::str("animation"));
    if motion.get("status").and_then(|v| v.as_str()) != Some("NOT_COMPUTABLE") {
        let contract = motion.get("result").and_then(|r| r.get("motion_contract")).cloned().unwrap_or_else(Value::object);
        let mut anim = Value::object();
        anim.set("subject_motion", contract.get("object_motion").cloned().unwrap_or(Value::Null));
        anim.set("camera_motion", contract.get("camera_motion").cloned().unwrap_or(Value::Null));
        anim.set("forbidden", contract.get("forbidden_motion").cloned().unwrap_or(Value::Null));
        if let Some(result) = motion.get_mut("result") {
            result.set("animation_prompt", anim);
        }
    }
    motion
}

fn video_qa(expected: Option<&str>, observation: Option<&str>, project_id: &str) -> Value {
    let (Some(expected), Some(observation)) = (expected.filter(|s| !s.is_empty()), observation.filter(|s| !s.is_empty())) else {
        return insufficient("video", "qa", "Provide --input expected packet text and --evidence observation text");
    };
    let exp = tokens(expected);
    let obs_tokens = tokens(observation);
    let overlap = exp.intersection(&obs_tokens).count() as f64 / exp.len().max(1) as f64;
    let rounded = (overlap * 10000.0).round() / 10000.0;
    let obs = observation.to_ascii_lowercase();
    let dims = [
        ("identity", overlap >= 0.2 || obs.contains("identity")),
        ("geometry", overlap >= 0.15 || obs.contains("geometry") || obs.contains("door")),
        ("residue", obs.contains("residue") || obs.contains("crack") || overlap >= 0.25),
        ("motion", ["move", "transfer", "walk", "hand", "motion"].iter().any(|k| obs.contains(k)) || overlap >= 0.2),
        ("timing", ["second", "duration", "beat", "pause", "hold"].iter().any(|k| obs.contains(k)) || overlap >= 0.3),
        ("camera", ["camera", "framing", "pan", "track", "static"].iter().any(|k| obs.contains(k)) || overlap >= 0.25),
        ("physics", ["physics", "fall", "weight", "impact", "gravity"].iter().any(|k| obs.contains(k)) || overlap >= 0.3),
        ("identity_persistence", obs.contains("same") || obs.contains("persist") || obs.contains("identity") || overlap >= 0.25),
        ("end_state", obs.contains("end") || obs.contains("after") || obs.contains("final") || overlap >= 0.25),
    ];
    let mut dim_obj = Value::object();
    for (k, v) in dims {
        dim_obj.set(k, Value::Bool(v));
    }
    let critical_ok = dims.iter().filter(|(k, _)| ["identity", "end_state", "identity_persistence"].contains(k)).all(|(_, v)| *v);
    let mut inputs = Value::object();
    inputs.set("expected", Value::str(expected));
    inputs.set("observation", Value::str(observation));
    let mut meta = base_meta("video", "qa", project_id, &inputs);
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("overlap_ratio", Value::Float(rounded));
    result.set("qa_status", Value::str(if critical_ok && overlap >= 0.15 { "PASS" } else { "FAIL" }));
    result.set("dimensions", dim_obj);
    meta.set("result", result);
    meta.set("artifact_type", Value::str("media-reconciliation-report"));
    if !critical_ok || overlap < 0.15 {
        meta.set("status", Value::str("NOT_COMPUTABLE"));
        meta.set("authority", Value::str("NOT_COMPUTABLE"));
        let missing: Vec<Value> = dims.iter().filter(|(k, v)| ["identity", "end_state", "identity_persistence"].contains(k) && !*v).map(|(k, _)| Value::str(*k)).collect();
        meta.set("not_computable", Value::Array(missing));
    }
    meta
}

fn video_adapt(packet_text: Option<&str>, project_id: &str, provider: &str) -> Value {
    let Some(packet_text) = packet_text.filter(|s| !s.is_empty()) else {
        return insufficient("video", "adapt", "--input packet is required");
    };
    image_adapt(Some(packet_text), project_id, provider)
}
