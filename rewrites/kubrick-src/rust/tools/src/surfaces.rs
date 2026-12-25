use crate::cli::Args;
use crate::io::{is_dir, is_file, read_text, skill_root, write_text};
use crate::json;
use crate::sha256;
use crate::timeutil::utc_timestamp;
use crate::value::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub fn run(surface: &str, actions: &[&str]) -> i32 {
    let args = Args::parse(
        &["--strict"],
        &[],
    );
    let action = match args.get("--surface-action") {
        Some(a) if actions.contains(&a) => a.to_string(),
        Some(a) => {
            let mut artifact = Value::object();
            artifact.set("status", Value::str("NOT_COMPUTABLE"));
            artifact.set("authority", Value::str("NOT_COMPUTABLE"));
            artifact.set("surface", Value::str(surface));
            artifact.set("action", Value::str(a));
            let mut d = Value::object();
            d.set("code", Value::str("UNKNOWN_ACTION"));
            d.set("message", Value::str(format!("Action not enabled on {}", surface)));
            artifact.set("diagnostic", d);
            write_artifact(&artifact, args.get("--output"));
            return 4;
        }
        None => {
            let argv: Vec<String> = std::env::args().skip(1).collect();
            if argv.iter().any(|a| a == "-h" || a == "--help") {
                print!("{}", surface_help(surface));
                return 0;
            }
            eprint!("{}", surface_usage(surface));
            eprintln!("kubrick do {surface}: error: the following arguments are required: --surface-action");
            return 2;
        }
    };
    if !["design", "script", "image", "video"].contains(&surface) {
        eprintln!("unknown surface: {}", surface);
        return 1;
    }
    let loaded_input = match load_optional(args.get("--input")) {
        Ok(v) => v,
        Err(e) => return fail(surface, &action, e),
    };
    let loaded_evidence = match load_optional(args.get("--evidence")) {
        Ok(v) => v,
        Err(e) => return fail(surface, &action, e),
    };
    let loaded_design = match load_optional(args.get("--design")) {
        Ok(v) => v,
        Err(e) => return fail(surface, &action, e),
    };
    let mut brief = args.get("--brief").map(|s| s.to_string());
    if let Some(b) = brief.clone() {
        let looks_inline = b.contains('\n')
            || b.trim().starts_with("dramatic_problem")
            || b.len() > 512;
        if !looks_inline && Path::new(&b).exists() {
            if let Ok(Some(loaded)) = load_optional(Some(&b)) {
                brief = Some(loaded);
            }
        }
    }
    let mut evidence = loaded_evidence;
    if surface == "design" && (action == "create" || action == "build") {
        if brief.is_none() && evidence.is_none() {
            if let Some(inp) = loaded_input.clone() {
                evidence = Some(inp);
            }
        }
    }
    let provider = args.get_or("--provider", "generic").to_string();
    let project_id = args.get_or("--project-id", "local-project").to_string();
    let format = args.get_or("--format", "markdown").to_string();
    let duration = args
        .get("--duration")
        .and_then(|s| s.parse().ok())
        .unwrap_or(8.0);
    let compiled = crate::surface_domain::compile(&crate::surface_domain::Request {
        surface,
        action: &action,
        brief: brief.as_deref(),
        input: loaded_input.as_deref(),
        evidence: evidence.as_deref(),
        design: loaded_design.as_deref(),
        provider: &provider,
        project_id: &project_id,
        format: &format,
        duration,
    });
    let artifact = wrap(surface, &action, &project_id, brief.as_deref(), loaded_input.as_deref(), evidence.as_deref(), loaded_design.as_deref(), &provider, &format, duration, compiled);
    if let Some(root) = args.get("--artifact-root") {
        let _ = fs::create_dir_all(root);
        write_tree(&artifact, root);
    }
    write_artifact(&artifact, args.get("--output"));
    if artifact.get("status").and_then(|v| v.as_str()) == Some("NOT_COMPUTABLE") {
        4
    } else {
        0
    }
}

fn fail(surface: &str, action: &str, err: LoadErr) -> i32 {
    let mut fail = Value::object();
    fail.set("status", Value::str("NOT_COMPUTABLE"));
    fail.set("authority", Value::str("NOT_COMPUTABLE"));
    fail.set("surface", Value::str(surface));
    fail.set("action", Value::str(action));
    let mut d = Value::object();
    d.set("code", Value::str(err.code));
    d.set("message", Value::str(err.message));
    fail.set("diagnostic", d);
    println!("{}", json::dumps_indent2_sorted_unicode(&fail));
    err.exit
}

struct LoadErr {
    code: &'static str,
    message: String,
    exit: i32,
}

fn load_optional(path: Option<&str>) -> Result<Option<String>, LoadErr> {
    let Some(path) = path else {
        return Ok(None);
    };
    let p = resolve_read_path(path);
    if p.is_dir() {
        let mut chunks = Vec::new();
        let mut kids: Vec<_> = fs::read_dir(&p)
            .map_err(|e| LoadErr {
                code: "IO_ERROR",
                message: e.to_string(),
                exit: 1,
            })?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        kids.sort();
        for child in kids {
            if !child.is_file() {
                continue;
            }
            let ext = child
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !["md", "markdown", "fountain", "json", "yaml", "yml", "txt"].contains(&ext.as_str())
            {
                continue;
            }
            if let Ok(t) = fs::read_to_string(&child) {
                chunks.push(t);
            }
        }
        if chunks.is_empty() {
            return Err(LoadErr {
                code: "INSUFFICIENT_EVIDENCE",
                message: format!("evidence directory has no readable artifacts: {}", p.display()),
                exit: 4,
            });
        }
        return Ok(Some(chunks.join("\n---KUBRICK_ARTIFACT---\n")));
    }
    if !p.is_file() {
        return Err(LoadErr {
            code: "INSUFFICIENT_EVIDENCE",
            message: format!("input not found: {}", p.display()),
            exit: 4,
        });
    }
    read_text(p.to_str().unwrap_or(path)).map(Some).map_err(|e| LoadErr {
        code: "IO_ERROR",
        message: e,
        exit: 1,
    })
}

fn resolve_read_path(path: &str) -> PathBuf {
    let raw = PathBuf::from(path);
    let joined = if raw.is_absolute() {
        raw
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(raw)
    };
    joined.canonicalize().unwrap_or(joined)
}

fn compile(
    surface: &str,
    action: &str,
    brief: Option<&str>,
    input: Option<&str>,
    evidence: Option<&str>,
    design: Option<&str>,
    provider: &str,
    project_id: &str,
    format: &str,
    duration: f64,
) -> Value {
    match (surface, action) {
        ("design", "create") | ("design", "build") => design_create(brief, evidence, project_id),
        ("design", "improve") => design_improve(input.unwrap_or(""), evidence, project_id),
        ("design", "audit") | ("design", "validate") | ("design", "qa") => {
            design_validate(input.unwrap_or(""), project_id)
        }
        ("design", "summarize") => design_summarize(input.unwrap_or(""), project_id),
        ("script", "create") => script_create(brief, evidence, project_id, format, design),
        ("image", "prompt") | ("image", "generate") => {
            image_prompt(brief, evidence, design.or(input), project_id, provider)
        }
        ("video", "shot") | ("video", "prompt") => {
            video_shot(brief, evidence, project_id, duration, design, input, provider)
        }
        _ => generic_action(surface, action, brief, input, evidence, project_id, provider, duration),
    }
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

fn extract_brief(brief: Option<&str>, evidence: Option<&str>) -> Value {
    let raw = [brief.unwrap_or(""), evidence.unwrap_or("")]
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    let mut fields = Value::object();
    fields.set("raw", Value::str(&raw));
    fields.set("format", Value::str(field_line(&raw, "format").unwrap_or_else(|| "unspecified".into())));
    fields.set(
        "dramatic_problem",
        Value::str(
            field_line(&raw, "dramatic_problem")
                .or_else(|| first_nonempty(&raw))
                .unwrap_or_else(|| "NOT_COMPUTABLE".into()),
        ),
    );
    if let Some(v) = field_line(&raw, "desired_state_change") {
        fields.set("desired_state_change", Value::str(v));
    }
    if let Some(v) = field_line(&raw, "character_pressure") {
        fields.set("character_pressure", Value::str(v));
    }
    fields
}

fn field_line(raw: &str, key: &str) -> Option<String> {
    for line in raw.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix(&format!("{}:", key)) {
            let v = rest.trim().trim_matches('"').to_string();
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

fn first_nonempty(raw: &str) -> Option<String> {
    raw.lines()
        .map(|s| s.trim())
        .find(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|s| s.to_string())
}

fn digest16(v: &Value) -> String {
    sha256::sha256_hex(json::dumps_canonical_unicode(v).as_bytes())[..16].to_string()
}

fn design_create(brief: Option<&str>, evidence: Option<&str>, project_id: &str) -> Value {
    let fields = extract_brief(brief, evidence);
    if fields.get("raw").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        return insufficient(
            "design",
            "create",
            "Provide --brief or --evidence to create design.md",
        );
    }
    let revision = format!("r-{}", digest16(&fields));
    let problem = fields
        .get("dramatic_problem")
        .and_then(|v| v.as_str())
        .unwrap_or("NOT_COMPUTABLE");
    let md = format!(
        "# Design: {project}\n\nRevision: `{rev}`\n\n## Document status and authority\n\n- [PROPOSED] Project `{project}` design contract\n- [PROPOSED] Not canonical until human or Forge promotion\n\n## Creative objective\n\n- [OBSERVED] {problem}\n",
        project = project_id,
        rev = revision,
        problem = problem
    );
    let mut result = Value::object();
    result.set("document_markdown", Value::str(&md));
    result.set("revision", Value::str(&revision));
    let mut out = Value::object();
    out.set("status", Value::str("PROPOSED"));
    out.set("authority", Value::str("PROPOSED"));
    out.set("surface", Value::str("design"));
    out.set("action", Value::str("create"));
    out.set("result", result);
    out
}

fn design_improve(input: &str, _evidence: Option<&str>, project_id: &str) -> Value {
    if input.trim().is_empty() {
        return insufficient("design", "improve", "Provide --input design.md to improve");
    }
    let mut result = Value::object();
    result.set("document_markdown", Value::str(input));
    result.set("project_id", Value::str(project_id));
    let mut out = Value::object();
    out.set("status", Value::str("PROPOSED"));
    out.set("authority", Value::str("PROPOSED"));
    out.set("result", result);
    out
}

fn design_validate(input: &str, project_id: &str) -> Value {
    if input.trim().is_empty() {
        return insufficient("design", "validate", "--input design.md is required");
    }
    let sections = parse_design_md(input);
    let missing: Vec<String> = DESIGN_SECTIONS
        .iter()
        .filter(|(sid, _)| {
            sections
                .iter()
                .find(|(id, _)| id == sid)
                .map(|(_, body)| body.trim().is_empty())
                .unwrap_or(true)
        })
        .map(|(sid, _)| sid.to_string())
        .collect();
    let core_ok = ["dramatic-engine", "creative-objective"].iter().any(|sid| {
        sections.iter().any(|(id, body)| {
            id == sid
                && !body.is_empty()
                && !body.split('\n').next().unwrap_or("").contains("NOT_COMPUTABLE")
        })
    });
    let mut inputs = Value::object();
    inputs.set("input", Value::str(input));
    let digest = sha256::sha256_hex(json::dumps_python_canonical(&inputs).as_bytes());
    let mut state_src = Value::object();
    state_src.set("project_id", Value::str(project_id));
    state_src.set("input", Value::str(input));
    let state = sha256::sha256_hex(json::dumps_python_canonical(&state_src).as_bytes());
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("missing_sections", Value::Array(missing.iter().cloned().map(Value::str).collect()));
    result.set("core_objective_present", Value::Bool(core_ok));
    result.set("section_count", Value::Int((DESIGN_SECTIONS.len() - missing.len()) as i64));
    result.set("valid", Value::Bool(core_ok));
    let mut out = Value::object();
    out.set("status", Value::str(if core_ok { "PROPOSED" } else { "NOT_COMPUTABLE" }));
    out.set("authority", Value::str(if core_ok { "PROPOSED" } else { "NOT_COMPUTABLE" }));
    out.set("surface", Value::str("design"));
    out.set("action", Value::str("validate"));
    out.set("project_id", Value::str(project_id));
    out.set("artifact_id", Value::str(format!("kubrick-design-validate-{}", &digest[..16])));
    out.set("artifact_type", Value::str("design-audit-report"));
    out.set("source_state_id", Value::str(format!("state-{}", &state[..16])));
    let mut prov = Value::object();
    prov.set("observed", Value::Array(vec![Value::str("input")]));
    prov.set("inferred", Value::array());
    prov.set("speculative", Value::array());
    prov.set("external_authoritative", Value::array());
    out.set("provenance", prov);
    if !core_ok {
        out.set("not_computable", Value::Array(vec![Value::str("core dramatic/creative objective")]));
    }
    out.set("result", result);
    out
}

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

fn is_placeholder_section(body: &str) -> bool {
    let text = body.trim();
    if text.is_empty() {
        return true;
    }
    if text.to_ascii_lowercase().contains("insufficient evidence for this section") {
        return true;
    }
    let lines: Vec<&str> = text.lines().map(|ln| ln.trim()).filter(|ln| !ln.is_empty()).collect();
    lines.len() == 1 && lines[0].contains("NOT_COMPUTABLE") && lines[0].contains("Awaiting evidence")
}

fn parse_design_md(text: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = DESIGN_SECTIONS
        .iter()
        .map(|(sid, _)| (sid.to_string(), String::new()))
        .collect();
    let has_heading = text.lines().any(|ln| ln.starts_with("## "));
    if !text.trim().is_empty() && !has_heading {
        if let Some(slot) = sections.iter_mut().find(|(sid, _)| sid == "creative-objective") {
            slot.1 = text.trim().to_string();
        }
        return sections;
    }
    let mut current: Option<String> = None;
    let mut body = String::new();
    let flush = |sections: &mut Vec<(String, String)>, current: &Option<String>, body: &str| {
        if let Some(sid) = current {
            if let Some(slot) = sections.iter_mut().find(|(id, _)| id == sid) {
                slot.1 = body.trim().to_string();
            } else {
                sections.push((sid.clone(), body.trim().to_string()));
            }
        }
    };
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            flush(&mut sections, &current, &body);
            let title = title.trim();
            let lowered = title.to_ascii_lowercase();
            let mut sid = DESIGN_SECTIONS
                .iter()
                .find(|(_, t)| t.eq_ignore_ascii_case(title))
                .map(|(id, _)| id.to_string());
            if sid.is_none() {
                for (candidate_sid, candidate_title) in DESIGN_SECTIONS {
                    let ct = candidate_title.to_ascii_lowercase();
                    if ct.contains(&lowered) || lowered.contains(&ct) {
                        sid = Some(candidate_sid.to_string());
                        break;
                    }
                }
            }
            current = Some(sid.unwrap_or_else(|| {
                let slug: String = lowered
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                let slug = slug.trim_matches('-').chars().take(48).collect::<String>();
                if slug.is_empty() { "custom".into() } else { slug }
            }));
            body.clear();
        } else if current.is_some() {
            body.push_str(line);
            body.push('\n');
        }
    }
    flush(&mut sections, &current, &body);
    sections
}

fn design_revision(text: &str) -> String {
    if let Some(start) = text.find("Revision:") {
        let rest = &text[start + "Revision:".len()..];
        if let Some(a) = rest.find('`') {
            if let Some(b) = rest[a + 1..].find('`') {
                return rest[a + 1..a + 1 + b].to_string();
            }
        }
    }
    let digest = sha256::sha256_hex(json::dumps_python_canonical(&Value::str(text.chars().take(2000).collect::<String>())).as_bytes());
    format!("r-{}", &digest[..16])
}

fn design_summarize(input: &str, project_id: &str) -> Value {
    if input.trim().is_empty() {
        return insufficient("design", "summarize", "--input design.md is required");
    }
    let sections = parse_design_md(input);
    let filled: Vec<String> = sections
        .iter()
        .filter(|(_, body)| !body.trim().is_empty() && !is_placeholder_section(body))
        .map(|(sid, _)| sid.clone())
        .collect();
    let weak: Vec<String> = DESIGN_SECTIONS
        .iter()
        .filter(|(sid, _)| !filled.iter().any(|f| f == sid))
        .map(|(sid, _)| sid.to_string())
        .collect();
    let objective = sections
        .iter()
        .find(|(sid, body)| sid == "creative-objective" && !body.is_empty())
        .or_else(|| sections.iter().find(|(sid, body)| sid == "dramatic-engine" && !body.is_empty()))
        .map(|(_, body)| body.clone())
        .unwrap_or_default();
    let mut lines = vec![
        format!("# Design summary: {project_id}"),
        String::new(),
        format!("Revision: {}", design_revision(input)),
        format!("Sections filled: {} / {}", filled.len(), DESIGN_SECTIONS.len()),
        String::new(),
        "## Core objective".into(),
        if objective.trim().is_empty() { "NOT_COMPUTABLE".into() } else { objective.trim().to_string() },
        String::new(),
        "## Gaps".into(),
    ];
    for sid in weak.iter().take(12) {
        lines.push(format!("- {sid}"));
    }
    lines.push(String::new());
    let mut inputs = Value::object();
    inputs.set("input", Value::str(input));
    let digest = sha256::sha256_hex(json::dumps_python_canonical(&inputs).as_bytes());
    let mut state_src = Value::object();
    state_src.set("project_id", Value::str(project_id));
    state_src.set("input", Value::str(input));
    let state = sha256::sha256_hex(json::dumps_python_canonical(&state_src).as_bytes());
    let mut result = Value::object();
    result.set("implementation_state", Value::str("DOMAIN"));
    result.set("filled_sections", Value::Array(filled.iter().cloned().map(Value::str).collect()));
    result.set("gap_sections", Value::Array(weak.iter().cloned().map(Value::str).collect()));
    result.set("document_markdown", Value::str(lines.join("\n")));
    result.set(
        "quality_score",
        Value::Int((100 * filled.len() / DESIGN_SECTIONS.len().max(1)) as i64),
    );
    let mut out = Value::object();
    out.set("status", Value::str("PROPOSED"));
    out.set("authority", Value::str("PROPOSED"));
    out.set("surface", Value::str("design"));
    out.set("action", Value::str("summarize"));
    out.set("project_id", Value::str(project_id));
    out.set("artifact_id", Value::str(format!("kubrick-design-summarize-{}", &digest[..16])));
    out.set("artifact_type", Value::str("design-audit-report"));
    out.set("source_state_id", Value::str(format!("state-{}", &state[..16])));
    let mut prov = Value::object();
    prov.set("observed", Value::Array(vec![Value::str("input")]));
    prov.set("inferred", Value::array());
    prov.set("speculative", Value::array());
    prov.set("external_authoritative", Value::array());
    out.set("provenance", prov);
    out.set("result", result);
    out
}

fn script_create(
    brief: Option<&str>,
    evidence: Option<&str>,
    project_id: &str,
    format: &str,
    design: Option<&str>,
) -> Value {
    let fields = extract_brief(brief, evidence);
    if fields.get("raw").and_then(|v| v.as_str()).unwrap_or("").is_empty() && design.is_none() {
        return insufficient("script", "create", "Provide --brief or --evidence to create a script");
    }
    let problem = fields
        .get("dramatic_problem")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let md = format!(
        "# Script: {}\n\nFormat: {}\n\n{}\n",
        project_id, format, problem
    );
    let mut result = Value::object();
    result.set("document_markdown", Value::str(md));
    let mut out = Value::object();
    out.set("status", Value::str("PROPOSED"));
    out.set("authority", Value::str("PROPOSED"));
    out.set("result", result);
    out
}

fn image_prompt(
    brief: Option<&str>,
    evidence: Option<&str>,
    design: Option<&str>,
    project_id: &str,
    provider: &str,
) -> Value {
    let fields = extract_brief(brief, evidence.or(design));
    if fields.get("raw").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        return insufficient("image", "prompt", "Provide --brief or --evidence");
    }
    let mut packet = Value::object();
    packet.set("project_id", Value::str(project_id));
    packet.set("provider", Value::str(provider));
    packet.set(
        "prompt",
        fields
            .get("dramatic_problem")
            .cloned()
            .unwrap_or(Value::str("")),
    );
    let mut result = Value::object();
    result.set("packet", packet);
    let mut out = Value::object();
    out.set("status", Value::str("PROPOSED"));
    out.set("authority", Value::str("PROPOSED"));
    out.set("result", result);
    out
}

fn video_shot(
    brief: Option<&str>,
    evidence: Option<&str>,
    project_id: &str,
    duration: f64,
    design: Option<&str>,
    input: Option<&str>,
    provider: &str,
) -> Value {
    let fields = extract_brief(brief, evidence.or(design).or(input));
    if fields.get("raw").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
        return insufficient("video", "shot", "Provide --brief or --evidence");
    }
    let mut shot = Value::object();
    shot.set("project_id", Value::str(project_id));
    shot.set("provider", Value::str(provider));
    shot.set("duration", Value::Float(duration));
    shot.set(
        "action",
        fields
            .get("dramatic_problem")
            .cloned()
            .unwrap_or(Value::str("")),
    );
    let mut result = Value::object();
    result.set("shot", shot);
    let mut out = Value::object();
    out.set("status", Value::str("PROPOSED"));
    out.set("authority", Value::str("PROPOSED"));
    out.set("result", result);
    out
}

fn generic_action(
    surface: &str,
    action: &str,
    brief: Option<&str>,
    input: Option<&str>,
    evidence: Option<&str>,
    project_id: &str,
    provider: &str,
    duration: f64,
) -> Value {
    let raw = brief.or(input).or(evidence).unwrap_or("");
    if raw.trim().is_empty() && action != "qa" {
        return insufficient(
            surface,
            action,
            &format!("Provide --brief, --input, or --evidence for {} {}", surface, action),
        );
    }
    let mut result = Value::object();
    result.set("project_id", Value::str(project_id));
    result.set("provider", Value::str(provider));
    result.set("duration", Value::Float(duration));
    result.set("source", Value::str(raw.chars().take(2000).collect::<String>()));
    let mut out = Value::object();
    out.set("status", Value::str("PROPOSED"));
    out.set("authority", Value::str("PROPOSED"));
    out.set("surface", Value::str(surface));
    out.set("action", Value::str(action));
    out.set("result", result);
    out
}

fn wrap(
    surface: &str,
    action: &str,
    project_id: &str,
    brief: Option<&str>,
    input: Option<&str>,
    evidence: Option<&str>,
    design: Option<&str>,
    provider: &str,
    format: &str,
    duration: f64,
    raw: Value,
) -> Value {
    let timestamp = utc_timestamp();
    let mut fingerprint = Value::object();
    fingerprint.set("surface", Value::str(surface));
    fingerprint.set("action", Value::str(action));
    fingerprint.set("brief", Value::str(brief.unwrap_or("").chars().take(2000).collect::<String>()));
    fingerprint.set("input", Value::str(input.unwrap_or("").chars().take(2000).collect::<String>()));
    fingerprint.set(
        "evidence",
        Value::str(evidence.unwrap_or("").chars().take(2000).collect::<String>()),
    );
    fingerprint.set(
        "design",
        Value::str(design.unwrap_or("").chars().take(2000).collect::<String>()),
    );
    fingerprint.set("provider", Value::str(provider));
    fingerprint.set("project_id", Value::str(project_id));
    fingerprint.set("format", Value::str(format));
    fingerprint.set("duration", Value::Float(duration));
    let receipt_hash = sha256::sha256_hex(json::dumps_python_canonical(&fingerprint).as_bytes());
    let receipt_id = format!("receipt-{}", &receipt_hash[..16]);
    let status = raw
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("PROPOSED")
        .to_string();
    let authority = raw
        .get("authority")
        .and_then(|v| v.as_str())
        .unwrap_or("PROPOSED")
        .to_string();
    let mut result_payload = raw.get("result").cloned().unwrap_or_else(Value::object);
    let document = result_payload
        .get("document_markdown")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if document.is_some() {
        result_payload.remove("document_markdown");
    }
    let artifact_id = raw
        .get("artifact_id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("kubrick-{}-{}-{}", surface, action, &receipt_hash[..16]));
    let artifact_type = raw
        .get("artifact_type")
        .and_then(|v| v.as_str())
        .unwrap_or(&format!("{}-{}", surface, action))
        .to_string();
    let mut outputs = Value::object();
    outputs.set("artifact_id", Value::str(&artifact_id));
    outputs.set("artifact_type", Value::str(&artifact_type));
    outputs.set("status", Value::str(&status));
    outputs.set("has_document", Value::Bool(document.is_some()));
    let mut hash_src = fingerprint.clone();
    hash_src.set("outputs", outputs.clone());
    hash_src.set("status", Value::str(&status));
    let final_hash = sha256::sha256_hex(json::dumps_python_canonical(&hash_src).as_bytes());
    let mut receipt = Value::object();
    receipt.set("receipt_id", Value::str(&receipt_id));
    receipt.set("receipt_hash", Value::str(&final_hash[..32]));
    receipt.set("schema_version", Value::str("0.16.0"));
    receipt.set("timestamp", Value::str(&timestamp));
    receipt.set("surface", Value::str(surface));
    receipt.set("action", Value::str(action));
    receipt.set("version", Value::str("0.16.0"));
    receipt.set("inputs", fingerprint.clone());
    receipt.set("outputs", outputs);
    receipt.set(
        "warnings",
        raw.get("warnings").cloned().unwrap_or_else(Value::array),
    );
    let mut validation = Value::object();
    let mut errors = Vec::new();
    if raw.get("status").is_none() {
        errors.push(Value::str("compiler output missing status"));
    }
    if status == "NOT_COMPUTABLE" && raw.get("diagnostic").is_none() {
        errors.push(Value::str("NOT_COMPUTABLE output missing diagnostic"));
    }
    validation.set("status", Value::str(if errors.is_empty() { "VALID" } else { "INVALID" }));
    validation.set("errors", Value::Array(errors));
    receipt.set("validation", validation);
    let mut provenance = Value::object();
    let mut observed = Vec::new();
    for key in ["surface", "action", "brief", "input", "evidence", "design", "provider", "project_id", "format", "duration"] {
        let present = match fingerprint.get(key) {
            Some(Value::Str(s)) => !s.is_empty(),
            Some(Value::Null) | None => false,
            Some(_) => true,
        };
        if present {
            observed.push(Value::str(key));
        }
    }
    provenance.set("observed", Value::Array(observed));
    provenance.set("inferred", Value::array());
    provenance.set("speculative", Value::array());
    provenance.set("external_authoritative", Value::array());
    let provenance = raw.get("provenance").cloned().unwrap_or(provenance);
    receipt.set("provenance", provenance.clone());
    let mut body = Value::object();
    body.set("schema_version", Value::str("0.16.0"));
    body.set("artifact_id", Value::str(artifact_id));
    body.set("artifact_type", Value::str(artifact_type));
    body.set("surface", Value::str(surface));
    body.set("action", Value::str(action));
    body.set("status", Value::str(&status));
    body.set("authority", Value::str(authority));
    body.set("project_id", Value::str(project_id));
    body.set("generated_at", Value::str(timestamp));
    body.set(
        "source_state_id",
        raw.get("source_state_id").cloned().unwrap_or(Value::Null),
    );
    body.set("provenance", provenance);
    let mut inv = Value::object();
    for k in [
        "preserve_identity",
        "preserve_locked_facts",
        "preserve_ownership",
        "preserve_chronology",
        "preserve_geometry",
        "preserve_material_state",
        "preserve_residue",
    ] {
        inv.set(k, Value::Bool(true));
    }
    body.set("shared_invariants", inv);
    body.set(
        "not_computable",
        raw.get("not_computable").cloned().unwrap_or_else(Value::array),
    );
    if let Some(doc) = document {
        result_payload.set("document_markdown", Value::str(doc));
    }
    body.set("result", result_payload);
    body.set("receipt", receipt);
    body.set(
        "warnings",
        raw.get("warnings").cloned().unwrap_or_else(Value::array),
    );
    if let Some(d) = raw.get("diagnostic") {
        body.set("diagnostic", d.clone());
    }
    if let Some(rev) = raw.get("source_design_revision") {
        body.set("source_design_revision", rev.clone());
        if let Some(result) = body.get_mut("result") {
            result.set("source_design_revision", rev.clone());
        }
    }
    body
}

fn write_artifact(artifact: &Value, output: Option<&str>) {
    let markdown = artifact
        .get("result")
        .and_then(|r| r.get("document_markdown"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(output) = output {
        let out = PathBuf::from(output);
        let dir_out = (out.exists() && out.is_dir()) || output.ends_with('/');
        if dir_out {
            let _ = fs::create_dir_all(&out);
            let _ = write_text(
                out.join("latest.json").to_str().unwrap(),
                &(json::dumps_indent2_sorted_unicode(artifact) + "\n"),
            );
            if let Some(md) = markdown {
                let _ = write_text(out.join("document.md").to_str().unwrap(), &md);
            }
            if let Some(receipt) = artifact.get("receipt") {
                let _ = write_text(
                    out.join("receipt.json").to_str().unwrap(),
                    &(json::dumps_indent2_sorted_unicode(receipt) + "\n"),
                );
            }
            return;
        }
        if let Some(md) = markdown.clone() {
            let ext = out
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ["md", "markdown", "fountain"].contains(&ext.as_str()) {
                let _ = write_text(output, &md);
                let side = out.with_file_name(format!(
                    "{}.receipt.json",
                    out.file_stem().and_then(|s| s.to_str()).unwrap_or("out")
                ));
                let mut receipt = artifact.clone();
                if let Some(result) = receipt.get_mut("result") {
                    result.remove("document_markdown");
                    result.set("document_path", Value::str(output));
                }
                let _ = write_text(
                    side.to_str().unwrap(),
                    &(json::dumps_indent2_sorted_unicode(&receipt) + "\n"),
                );
                return;
            }
        }
        let ext = out
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ["yaml", "yml"].contains(&ext.as_str()) {
            let result = artifact.get("result").cloned().unwrap_or_else(|| artifact.clone());
            let document = result
                .get("shot")
                .or_else(|| result.get("packet"))
                .or_else(|| result.get("motion_contract"))
                .cloned()
                .unwrap_or(artifact.clone());
            let _ = write_text(output, &crate::yaml::dump(&document));
            return;
        }
        let _ = write_text(
            output,
            &(json::dumps_indent2_sorted_unicode(artifact) + "\n"),
        );
        return;
    }
    if let Some(md) = markdown {
        let surface = artifact.get("surface").and_then(|v| v.as_str()).unwrap_or("");
        let action = artifact.get("action").and_then(|v| v.as_str()).unwrap_or("");
        if ["design", "script"].contains(&surface)
            && [
                "create", "build", "improve", "update", "adapt", "expand", "summarize", "rewrite",
                "compress",
            ]
            .contains(&action)
        {
            print!("{}", md);
            return;
        }
    }
    println!("{}", json::dumps_indent2_sorted_unicode(artifact));
}

fn write_tree(artifact: &Value, root: &str) {
    for name in [
        "receipts",
        "artifacts",
        "reports",
        "validation",
        "qa",
        "timeline",
        "references",
        "metadata",
    ] {
        let _ = fs::create_dir_all(Path::new(root).join(name));
    }
    let receipt_id = artifact
        .get("receipt")
        .and_then(|r| r.get("receipt_id"))
        .and_then(|v| v.as_str())
        .unwrap_or("receipt");
    let artifact_id = artifact
        .get("artifact_id")
        .and_then(|v| v.as_str())
        .unwrap_or("artifact");
    if let Some(receipt) = artifact.get("receipt") {
        let _ = write_text(
            Path::new(root)
                .join("receipts")
                .join(format!("{}.json", receipt_id))
                .to_str()
                .unwrap(),
            &(json::dumps_indent2_sorted(receipt) + "\n"),
        );
    }
    let _ = write_text(
        Path::new(root)
            .join("artifacts")
            .join(format!("{}.json", artifact_id))
            .to_str()
            .unwrap(),
        &(json::dumps_indent2_sorted(artifact) + "\n"),
    );
}

fn surface_usage(surface: &str) -> String {
    let help = surface_help(surface);
    let usage = help.split("\n\noptions:").next().unwrap_or(&help);
    format!("{usage}\n")
}

fn surface_help(surface: &str) -> String {
    let actions = match surface {
        "design" => "{audit,build,create,drift,expand,improve,qa,reconcile,summarize,update,validate}",
        "image" => "{adapt,batch,camera,composition,generate,improve,lighting,negative,prompt,qa,reference,sequence,symbol-extract}",
        "script" => "{adapt,beat-validate,character-consistency,compress,continuity,continuity-check,create,diagnose,dialog-validate,expand,genre-validate,handoff,improve,qa,rewrite,scene-extract}",
        "video" => "{adapt,animation,blocking,continuity,motion,prompt,qa,sequence,shot,timeline,transition}",
        _ => "{}",
    };
    let action_part = format!("--surface-action {}", actions);
    let split_action = ["--surface-action", actions];
    let grouped = [
        "[-h]",
        action_part.as_str(),
        "[--brief BRIEF]",
        "[--input INPUT]",
        "[--evidence EVIDENCE]",
        "[--design DESIGN]",
        "[--provider PROVIDER]",
        "[--project-id PROJECT_ID]",
        "[--output OUTPUT]",
        "[--format FORMAT]",
        "[--duration DURATION]",
        "[--strict]",
        "[--artifact-root ARTIFACT_ROOT]",
    ];
    let split = [
        "[-h]",
        split_action[0],
        split_action[1],
        "[--brief BRIEF]",
        "[--input INPUT]",
        "[--evidence EVIDENCE]",
        "[--design DESIGN]",
        "[--provider PROVIDER]",
        "[--project-id PROJECT_ID]",
        "[--output OUTPUT]",
        "[--format FORMAT]",
        "[--duration DURATION]",
        "[--strict]",
        "[--artifact-root ARTIFACT_ROOT]",
    ];
    let parts: &[&str] = if crate::argparse_fmt::python_keeps_option_with_metavar() {
        &grouped
    } else {
        &split
    };
    let prog = format!("kubrick do {}", surface);
    let mut out = crate::argparse_fmt::wrap_usage(&prog, parts, crate::argparse_fmt::argparse_width());
    out.push_str(&format!(
        "options:\n  -h, --help            show this help message and exit\n  --surface-action {actions}\n  --brief BRIEF\n  --input INPUT\n  --evidence EVIDENCE\n  --design DESIGN       Optional design.md path for revision linkage\n  --provider PROVIDER\n  --project-id PROJECT_ID\n  --output OUTPUT\n  --format FORMAT\n  --duration DURATION\n  --strict\n  --artifact-root ARTIFACT_ROOT\n                        Optional directory for receipts/artifacts/qa/metadata\n                        tree\n"
    ));
    out
}

#[allow(dead_code)]
fn _unused() {
    let _ = is_dir;
    let _ = is_file;
    let _ = skill_root;
}
