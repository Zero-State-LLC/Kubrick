include!("../common.rs");

fn as_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

fn labels() -> &'static [(&'static str, &'static str)] {
    &[
        ("HOLD_REVIEW", "review_hold"),
        ("LOCALIZED_MATERIAL", "mask_edit"),
        ("LOCALIZED_LIGHT", "mask_edit"),
        ("FRAMING", "reboard"),
        ("MOTION_INFEASIBLE", "replan"),
        ("IDENTITY", "reference_fix"),
    ]
}

fn from_defect(code: &str) -> &'static str {
    match code {
        "VLM_HOLD_FAIL" => "HOLD_REVIEW",
        "identity" | "open_copy" | "ref_copy" | "lens_side" => "IDENTITY",
        "material" => "LOCALIZED_MATERIAL",
        "light_emitter" => "LOCALIZED_LIGHT",
        "crop_line" | "head_ratio" | "edge_cut" => "FRAMING",
        "push_drift" | "small_motion" => "MOTION_INFEASIBLE",
        _ => "",
    }
}

fn label_of(defect: &Value) -> String {
    let named = as_text(defect.get("label"));
    if !named.is_empty() { named } else { from_defect(&as_text(defect.get("defect_code"))).to_string() }
}

fn ambiguous(defect: &Value, label: &str) -> bool {
    let jev = as_text(defect.get("jev_label"));
    if !jev.is_empty() && jev != label { return true; }
    matches!(defect.get("labels"), Some(Value::List(items)) if items.len() > 1)
}

fn provider(defect: &Value, label: &str) -> Option<String> {
    let chosen = {
        let named = as_text(defect.get("provider"));
        if !named.is_empty() { named } else if label == "LOCALIZED_MATERIAL" { "aleph".into() } else if label == "LOCALIZED_LIGHT" { "luma_modify".into() } else { String::new() }
    };
    if ["aleph", "luma_modify", "wan_vace"].contains(&chosen.as_str()) { Some(chosen) } else { None }
}

fn instruction(defect: &Value, label: &str) -> String {
    let detail = as_text(defect.get("detail"));
    if detail.to_lowercase().contains("nail") {
        return "mask the faint nails; do not retake the shot".into();
    }
    match label {
        "HOLD_REVIEW" => "review the failed hold at the observed samples before choosing a repair".into(),
        "LOCALIZED_LIGHT" => "mask the localized emitter and keep it dark".into(),
        "LOCALIZED_MATERIAL" => "mask the localized material and keep the rest of the frame".into(),
        "FRAMING" => "re-board the shot before another video take".into(),
        "MOTION_INFEASIBLE" => "re-plan the move; do not spend a retake on the same action".into(),
        _ => "fix the reference pack before another take".into(),
    }
}

fn trigger_kinds() -> Vec<String> {
    let path = skill_root().join("schemas/drift-registry.schema.json");
    let loaded = parse_json(&fs::read_to_string(path).unwrap_or_default()).unwrap_or(Value::Null);
    let mut kinds = Vec::new();
    if let Some(Value::List(items)) = loaded.get("properties").and_then(|p| p.get("entries")).and_then(|e| e.get("items")).and_then(|i| i.get("properties")).and_then(|p| p.get("trigger")).and_then(|t| t.get("properties")).and_then(|p| p.get("kind")).and_then(|k| k.get("enum")) {
        for item in items {
            kinds.push(as_text(Some(item)));
        }
    }
    kinds
}

fn date_ok(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn slug(text: &str) -> String {
    let mut out = String::from("draft-");
    let mut dash = false;
    for ch in text.to_lowercase().chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

fn drift_entry(defect: &Value, label: &str, instruction: &str, document: &Value, kinds: &[String]) -> (Option<Value>, Vec<String>) {
    let mut missing = Vec::new();
    let shot = as_text(defect.get("shot"));
    let trigger_kind = as_text(defect.get("trigger_kind"));
    if !kinds.iter().any(|k| k == &trigger_kind) { missing.push("trigger_kind".into()); }
    let model = {
        let a = as_text(defect.get("model"));
        if !a.is_empty() { a } else { as_text(document.get("model")) }
    };
    if model.is_empty() { missing.push("model".into()); }
    let effect = as_text(defect.get("detail"));
    if effect.is_empty() { missing.push("effect".into()); }
    let observed = {
        let a = as_text(defect.get("observed_on"));
        if !a.is_empty() { a } else { as_text(document.get("observed_on")) }
    };
    if !date_ok(&observed) { missing.push("observed_on".into()); }
    let mut evidence = as_text(defect.get("evidence"));
    if evidence.is_empty() {
        if !shot.is_empty() {
            let jev = {
                let j = as_text(defect.get("jev_label"));
                if j.is_empty() { "none".into() } else { j }
            };
            evidence = format!("shot {shot}: QC label {label}, Jev label {jev}");
        } else {
            missing.push("evidence".into());
        }
    }
    if !missing.is_empty() {
        missing.sort();
        return (None, missing);
    }
    let mut trigger = vec![("kind".into(), Value::Str(trigger_kind.clone()))];
    let feature = as_text(defect.get("feature"));
    if !feature.is_empty() { trigger.push(("feature".into(), Value::Str(feature))); }
    let raw = format!("{}-{}-{}", if shot.is_empty() { "plan" } else { &shot }, label, trigger_kind);
    let entry = Value::Map(vec![
        ("id".into(), Value::Str(slug(&raw))),
        ("model".into(), Value::Str(model)),
        ("trigger".into(), Value::Map(trigger)),
        ("effect".into(), Value::Str(effect)),
        ("mitigations".into(), Value::List(vec![Value::Str(instruction.into())])),
        ("failed_mitigations".into(), Value::List(vec![])),
        ("evidence".into(), Value::Str(evidence)),
        ("observed_on".into(), Value::Str(observed)),
    ]);
    (Some(entry), vec![])
}

fn draft(defect: &Value, label: &str, document: &Value) -> Value {
    let mut draft = vec![
        ("code".into(), Value::Str("AMBIGUOUS_ROUTE".into())),
        ("shot".into(), {
            let shot = as_text(defect.get("shot"));
            if shot.is_empty() { Value::Null } else { Value::Str(shot) }
        }),
        ("label".into(), Value::Str(if label.is_empty() { as_text(defect.get("jev_label")) } else { label.into() })),
        ("status".into(), Value::Str("PROPOSED".into())),
        ("authority".into(), Value::Str("PROPOSED".into())),
        ("applied".into(), Value::Bool(false)),
        ("needs_human_approval".into(), Value::Bool(true)),
    ];
    let (entry, missing) = drift_entry(defect, label, &instruction(defect, label), document, &trigger_kinds());
    if let Some(entry) = entry {
        draft.push(("drift_entry".into(), entry));
    } else {
        draft.push(("missing_fields".into(), Value::List(missing.into_iter().map(Value::Str).collect())));
    }
    Value::Map(draft)
}

fn route(document: &Value) -> Value {
    let mut routes = Vec::new();
    let mut drafts = Vec::new();
    let mut errors = Vec::new();
    if let Some(Value::List(defects)) = document.get("defects") {
        for defect in defects {
            if defect.as_map().is_none() { continue; }
            let label = label_of(defect);
            if label.is_empty() || !labels().iter().any(|(k, _)| *k == label) {
                errors.push(format!("unknown route label {}", if label.is_empty() { "missing" } else { &label }));
                continue;
            }
            if ambiguous(defect, &label) {
                drafts.push(draft(defect, &label, document));
                continue;
            }
            let action = labels().iter().find(|(k, _)| *k == label).unwrap().1;
            let shot = as_text(defect.get("shot"));
            let mut row = vec![
                ("shot".into(), if shot.is_empty() { Value::Null } else { Value::Str(shot) }),
                ("label".into(), Value::Str(label.clone())),
                ("action".into(), Value::Str(action.into())),
                ("full_retake".into(), Value::Bool(false)),
                ("instruction".into(), Value::Str(instruction(defect, &label))),
            ];
            for key in ["hold_id", "t_start", "t_end", "failed_samples"] {
                if let Some(v) = defect.get(key) { row.push((key.into(), v.clone())); }
            }
            if action == "mask_edit" {
                match provider(defect, &label) {
                    Some(p) => {
                        row.push(("provider".into(), Value::Str(p)));
                        row.push(("mask".into(), Value::Str("sam2_track".into())));
                    }
                    None => {
                        errors.push("mask provider must be aleph, luma_modify, or wan_vace".into());
                        continue;
                    }
                }
            }
            routes.push(Value::Map(row));
        }
    }
    let status = if errors.is_empty() { "PROPOSED" } else { "NOT_COMPUTABLE" };
    let mut report = vec![
        ("status".into(), Value::Str(status.into())),
        ("authority".into(), Value::Str(if status == "PROPOSED" { "PROPOSED".into() } else { "NOT_COMPUTABLE".into() })),
        ("routes".into(), Value::List(routes)),
        ("drift_drafts".into(), Value::List(drafts)),
        ("corpus_write".into(), Value::Bool(false)),
    ];
    if !errors.is_empty() {
        report.push(("errors".into(), Value::List(errors.into_iter().map(Value::Str).collect())));
    }
    Value::Map(report)
}

fn jsonschema_present() -> bool {
    std::process::Command::new("python3").args(["-c", "import jsonschema"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn abort_jsonschema() -> ! {
    let message = "jsonschema is required; install it with `python3 -m pip install -r requirements.txt`";
    if matches!(env::var("KUBRICK_DIAGNOSTICS").unwrap_or_default().to_lowercase().as_str(), "json" | "1" | "true") {
        eprintln!("{}", dumps_sorted_compact(&Value::Map(vec![
            ("code".into(), Value::Str("DEPENDENCY_MISSING".into())),
            ("context".into(), Value::Map(vec![
                ("install".into(), Value::Str("python3 -m pip install -r requirements.txt".into())),
                ("module".into(), Value::Str("jsonschema".into())),
                ("package".into(), Value::Str("jsonschema".into())),
            ])),
            ("exit_code".into(), Value::Int(4)),
            ("message".into(), Value::Str(message.into())),
            ("reason_vector".into(), Value::List(vec![Value::Str("DEPENDENCY_MISSING".into())])),
            ("recoverable".into(), Value::Bool(true)),
            ("schema_version".into(), Value::Str("1.0.0".into())),
            ("status".into(), Value::Str("DEPENDENCY_UNAVAILABLE".into())),
        ])));
    } else {
        eprintln!("{message}");
    }
    std::process::exit(4);
}

fn schema_error(entry: &Value) -> Option<String> {
    let required = ["id", "model", "trigger", "effect", "mitigations", "failed_mitigations", "evidence", "observed_on"];
    for key in required {
        if entry.get(key).is_none() {
            return Some(format!("'{key}' is a required property"));
        }
    }
    if let Some(map) = entry.as_map() {
        for (key, _) in map {
            if !required.contains(&key.as_str()) {
                return Some(format!("Additional properties are not allowed ('{key}' was unexpected)"));
            }
        }
    }
    let kind = entry.get("trigger").map(|t| as_text(t.get("kind"))).unwrap_or_default();
    if !trigger_kinds().iter().any(|k| k == &kind) {
        return Some(format!("'{kind}' is not one of [{}]", trigger_kinds().iter().map(|k| format!("'{k}'")).collect::<Vec<_>>().join(", ")));
    }
    if !date_ok(&as_text(entry.get("observed_on"))) {
        return Some(format!("'{}' does not match '^[0-9]{{4}}-[0-9]{{2}}-[0-9]{{2}}$'", as_text(entry.get("observed_on"))));
    }
    None
}

fn validate_drafts(drafts: &[Value]) -> Value {
    if !jsonschema_present() { abort_jsonschema(); }
    let mut errors = Vec::new();
    let mut seen = Vec::new();
    for (index, draft) in drafts.iter().enumerate() {
        let n = index + 1;
        let entry = draft.get("drift_entry");
        if entry.and_then(|e| e.as_map()).is_none() {
            let detail = match draft.get("missing_fields") {
                Some(Value::List(items)) => items.iter().map(py_str).collect::<Vec<_>>().join(", "),
                _ => String::new(),
            };
            errors.push(format!("draft {n} has no drift_entry (missing: {})", if detail.is_empty() { "unknown" } else { &detail }));
            continue;
        }
        let entry = entry.unwrap();
        let ident = as_text(entry.get("id"));
        if seen.contains(&ident) {
            errors.push(format!("draft {n} repeats drift id {ident}"));
        }
        seen.push(ident);
        if let Some(err) = schema_error(entry) {
            errors.push(format!("draft {n} fails the drift schema: {err}"));
        }
    }
    Value::List(errors.into_iter().map(Value::Str).collect())
}

fn apply_drafts(drafts: &[Value], out: Option<&str>, approved_by: &str) -> Value {
    let refused = |message: &str, errors: Option<Value>| {
        let mut row = vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("authority".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("applied".into(), Value::Bool(false)),
            ("corpus_write".into(), Value::Bool(false)),
            ("message".into(), Value::Str(message.into())),
        ];
        if let Some(errors) = errors { row.push(("errors".into(), errors)); }
        Value::Map(row)
    };
    if approved_by.trim().is_empty() {
        return refused("human approval is required before a corpus write", None);
    }
    let mut errors = match validate_drafts(drafts) {
        Value::List(items) => items.iter().map(py_str).collect::<Vec<_>>(),
        _ => vec![],
    };
    if drafts.is_empty() { errors.push("no drafts to approve".into()); }
    if !errors.is_empty() {
        return refused("drafts do not validate", Some(Value::List(errors.into_iter().map(Value::Str).collect())));
    }
    if let Some(out) = out {
        let registry = skill_root().join("assets/drift/known_drift.yaml");
        if Path::new(out).canonicalize().ok() == registry.canonicalize().ok() {
            return refused("the known-drift registry is changed by a reviewed PR", None);
        }
    }
    let entries: Vec<Value> = drafts.iter().filter_map(|d| d.get("drift_entry").cloned()).collect();
    let patch = Value::Map(vec![
        ("version".into(), Value::Str("draft".into())),
        ("entries".into(), Value::List(entries)),
    ]);
    if let Some(out) = out {
        let text = format!("{}\n", dumps_indent2_sorted(&patch));
        let _ = fs::write(out, text);
    }
    Value::Map(vec![
        ("status".into(), Value::Str("APPROVED".into())),
        ("authority".into(), Value::Str("PROPOSED".into())),
        ("approved_by".into(), Value::Str(approved_by.trim().into())),
        ("applied".into(), Value::Bool(false)),
        ("corpus_write".into(), Value::Bool(false)),
        ("patch".into(), patch),
        ("patch_path".into(), match out { Some(p) => Value::Str(p.into()), None => Value::Null }),
    ])
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let result = match call.as_str() {
        "route" => route(payload.get("document").unwrap_or(&Value::Map(vec![]))),
        "trigger_kinds" => Value::List(trigger_kinds().into_iter().map(Value::Str).collect()),
        "validate_drafts" => {
            let drafts = match payload.get("drafts") { Some(Value::List(items)) => items.clone(), _ => vec![] };
            validate_drafts(&drafts)
        }
        "apply_drafts" => {
            let drafts = match payload.get("drafts") { Some(Value::List(items)) => items.clone(), _ => vec![] };
            let out = payload.get_str("out");
            apply_drafts(&drafts, if out.is_empty() { None } else { Some(out.as_str()) }, &payload.get_str("approved_by"))
        }
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
