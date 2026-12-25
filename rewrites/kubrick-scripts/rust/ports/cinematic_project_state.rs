include!("../common.rs");

fn revision_digest(payload: &Value) -> String {
    sha256_hex(dumps_sorted_compact(payload).as_bytes())[..16].to_string()
}

fn revision_from_text(text: &str, prefix: &str) -> Value {
    if text.is_empty() {
        return Value::Null;
    }
    if let Some(start) = text.find("Revision:") {
        let rest = &text[start + "Revision:".len()..];
        if let Some(a) = rest.find('`') {
            if let Some(b) = rest[a + 1..].find('`') {
                return Value::Str(rest[a + 1..a + 1 + b].to_string());
            }
        }
    }
    let slice: String = text.chars().take(2000).collect();
    let digest = sha256_hex(dumps_sorted_compact(&Value::Str(slice)).as_bytes());
    Value::Str(format!("{prefix}-{}", &digest[..16]))
}

fn geometry_lines(brief: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in brief.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("- ") {
            out.push(rest.to_string());
        } else if line.starts_with("- ") {
            out.push(line[2..].to_string());
        }
    }
    // Python regex: (?m)^(?:\s*-\s*)(.+)$
    out.clear();
    for line in brief.lines() {
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'-' {
            let mut j = i + 1;
            if j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                    j += 1;
                }
                if j < line.len() {
                    out.push(line[j..].to_string());
                }
            }
        }
    }
    out
}

fn build(payload: &Value) -> Value {
    let project_id = payload.get_str("project_id");
    let design = payload.get("design_text").and_then(|v| v.as_str()).unwrap_or("");
    let script = payload.get("script_text").and_then(|v| v.as_str()).unwrap_or("");
    let brief = payload.get("brief").and_then(|v| v.as_str()).unwrap_or("");
    let design_opt = payload.get("design_text");
    let script_opt = payload.get("script_text");
    let brief_opt = payload.get("brief");
    let design_text = match design_opt { Some(Value::Str(s)) => Some(s.as_str()), _ => None };
    let script_text = match script_opt { Some(Value::Str(s)) => Some(s.as_str()), _ => None };
    let brief_text = match brief_opt { Some(Value::Str(s)) => Some(s.as_str()), _ => None };
    let _ = (design, script, brief);
    let design_rev = revision_from_text(design_text.unwrap_or(""), "r");
    let script_rev = revision_from_text(script_text.unwrap_or(""), "s");
    let design_rev = if design_text.is_none() { Value::Null } else { design_rev };
    let script_rev = if script_text.is_none() { Value::Null } else { script_rev };
    let mut blob_parts = Vec::new();
    if let Some(s) = brief_text { blob_parts.push(s); }
    if let Some(s) = design_text { blob_parts.push(s); }
    if let Some(s) = script_text { blob_parts.push(s); }
    let blob = blob_parts.join("\n");
    let mut dramatic = String::new();
    for line in blob.lines() {
        if line.trim().starts_with("dramatic_problem:") {
            dramatic = line.split_once(':').map(|(_, r)| r.trim().to_string()).unwrap_or_default();
            break;
        }
    }
    if dramatic.is_empty() {
        for line in blob.lines() {
            let t = line.trim();
            if !t.is_empty() && !t.starts_with('#') {
                dramatic = t.chars().take(240).collect();
                break;
            }
        }
    }
    let geometry = geometry_lines(brief_text.unwrap_or(""));
    let digest_payload = Value::Map(vec![
        ("project_id".into(), Value::Str(project_id.clone())),
        ("design".into(), design_rev.clone()),
        ("script".into(), script_rev.clone()),
    ]);
    let mut observed = Vec::new();
    if brief_text.is_some() { observed.push(Value::Str("brief".into())); }
    if design_text.is_some() { observed.push(Value::Str("design".into())); }
    if script_text.is_some() { observed.push(Value::Str("script".into())); }
    Value::Map(vec![
        ("schema_version".into(), Value::Str("0.16.0".into())),
        ("project_id".into(), Value::Str(project_id)),
        ("source_design_revision".into(), design_rev),
        ("source_script_revision".into(), script_rev),
        ("source_state_id".into(), Value::Str(format!("state-{}", revision_digest(&digest_payload)))),
        ("locked_invariants".into(), Value::Map(vec![
            ("preserve_identity".into(), Value::Bool(true)),
            ("preserve_locked_facts".into(), Value::Bool(true)),
            ("preserve_ownership".into(), Value::Bool(true)),
            ("preserve_chronology".into(), Value::Bool(true)),
            ("preserve_geometry".into(), Value::Bool(true)),
            ("preserve_material_state".into(), Value::Bool(true)),
            ("preserve_residue".into(), Value::Bool(true)),
        ])),
        ("dramatic_pressure".into(), Value::Str(if dramatic.is_empty() { "NOT_COMPUTABLE".into() } else { dramatic.clone() })),
        ("visual_grammar".into(), Value::List(geometry.into_iter().take(8).map(Value::Str).collect())),
        ("provider_independent_negatives".into(), Value::List(vec![
            Value::Str("named occult labels".into()),
            Value::Str("identity reset".into()),
            Value::Str("geometry reset".into()),
            Value::Str("residue erasure".into()),
        ])),
        ("not_computable".into(), if dramatic.is_empty() { Value::List(vec![Value::Str("dramatic_pressure".into())]) } else { Value::List(vec![]) }),
        ("authority".into(), Value::Str("PROPOSED".into())),
        ("generated_at".into(), Value::Str("STRIPPED".into())),
        ("provenance".into(), Value::Map(vec![
            ("observed".into(), Value::List(observed)),
            ("inferred".into(), Value::List(vec![])),
            ("speculative".into(), Value::List(vec![])),
            ("external_authoritative".into(), Value::List(vec![])),
        ])),
    ])
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let call = flag_value(&args, "--call").unwrap_or_else(|| "build".into());
    if call == "validate" {
        let required = ["project_id", "schema_version", "locked_invariants"];
        let mut missing = Vec::new();
        for key in required {
            if payload.get(key).is_none() {
                missing.push(Value::Str(format!("missing {key}")));
            }
        }
        let status = if missing.is_empty() { "VALID" } else { "INVALID" };
        println!("{}", dumps_indent2(&Value::Map(vec![
            ("status".into(), Value::Str(status.into())),
            ("errors".into(), Value::List(missing)),
        ])));
        return;
    }
    println!("{}", dumps_indent2(&build(&payload)));
}
