include!("../common.rs");

fn dump(payload: &Value) -> String {
    format!("{}\n", dumps_indent2_sorted(payload))
}

fn result_to_dict(result: &Value) -> Value {
    let artifact = result.get("artifact").cloned().unwrap_or(Value::Map(vec![]));
    let receipt = result.get("receipt").cloned().unwrap_or(Value::Map(vec![]));
    let mut body = vec![
        ("schema_version".into(), Value::Str("0.16.0".into())),
        ("artifact_id".into(), Value::Str(artifact.get_str("artifact_id"))),
        ("artifact_type".into(), Value::Str(artifact.get_str("artifact_type"))),
        ("surface".into(), Value::Str(result.get_str("surface"))),
        ("action".into(), Value::Str(result.get_str("action"))),
        ("status".into(), Value::Str(result.get_str("status"))),
        ("authority".into(), Value::Str(result.get_str("authority"))),
        ("project_id".into(), Value::Str(artifact.get_str("project_id"))),
        ("generated_at".into(), Value::Str(receipt.get_str("timestamp"))),
        ("source_state_id".into(), artifact.get("source_state_id").cloned().unwrap_or(Value::Null)),
        ("provenance".into(), receipt.get("provenance").cloned().unwrap_or(Value::Map(vec![]))),
        ("shared_invariants".into(), Value::Map(vec![
            ("preserve_identity".into(), Value::Bool(true)),
            ("preserve_locked_facts".into(), Value::Bool(true)),
            ("preserve_ownership".into(), Value::Bool(true)),
            ("preserve_chronology".into(), Value::Bool(true)),
            ("preserve_geometry".into(), Value::Bool(true)),
            ("preserve_material_state".into(), Value::Bool(true)),
            ("preserve_residue".into(), Value::Bool(true)),
        ])),
        ("not_computable".into(), artifact.get("not_computable").cloned().unwrap_or(Value::List(vec![]))),
        ("result".into(), artifact.get("payload").cloned().unwrap_or(Value::Map(vec![]))),
        ("receipt".into(), receipt.clone()),
        ("warnings".into(), artifact.get("warnings").cloned().unwrap_or(Value::List(vec![]))),
    ];
    if let Some(Value::Str(doc)) = result.get("document_markdown") {
        if let Some((_, Value::Map(payload))) = body.iter_mut().find(|(k, _)| k == "result") {
            map_set(payload, "document_markdown", Value::Str(doc.clone()));
        }
    }
    if let Some(Value::Str(rev)) = artifact.get("source_design_revision") {
        if !rev.is_empty() {
            body.push(("source_design_revision".into(), Value::Str(rev.clone())));
            if let Some((_, Value::Map(payload))) = body.iter_mut().find(|(k, _)| k == "result") {
                map_set(payload, "source_design_revision", Value::Str(rev.clone()));
            }
        }
    }
    if let Some(Value::Str(rev)) = artifact.get("source_script_revision") {
        if !rev.is_empty() {
            body.push(("source_script_revision".into(), Value::Str(rev.clone())));
        }
    }
    if let Some(diag) = result.get("diagnostic") {
        if diag != &Value::Null {
            body.push(("diagnostic".into(), diag.clone()));
        }
    }
    Value::Map(body)
}

fn write_artifact_tree(result: &Value, root: &str, write_document: bool) -> Value {
    let root_path = PathBuf::from(root);
    let names = ["receipts", "artifacts", "reports", "validation", "qa", "timeline", "references", "metadata"];
    for name in names {
        let _ = fs::create_dir_all(root_path.join(name));
    }
    let receipt = result.get("receipt").cloned().unwrap_or(Value::Map(vec![]));
    let artifact = result.get("artifact").cloned().unwrap_or(Value::Map(vec![]));
    let receipt_id = receipt.get_str("receipt_id");
    let artifact_id = artifact.get_str("artifact_id");
    let envelope = result_to_dict(result);
    let mut written = Vec::new();
    let receipt_path = root_path.join("receipts").join(format!("{receipt_id}.json"));
    let _ = fs::write(&receipt_path, dump(&receipt));
    written.push(("receipt".into(), Value::Str(receipt_path.display().to_string())));
    let artifact_path = root_path.join("artifacts").join(format!("{artifact_id}.json"));
    let _ = fs::write(&artifact_path, dump(&envelope));
    written.push(("artifact".into(), Value::Str(artifact_path.display().to_string())));
    let validation_path = root_path.join("validation").join(format!("{receipt_id}.validation.json"));
    let validation = receipt.get("validation").cloned().unwrap_or(Value::Map(vec![]));
    let _ = fs::write(&validation_path, dump(&validation));
    written.push(("validation".into(), Value::Str(validation_path.display().to_string())));
    let meta = Value::Map(vec![
        ("timestamp".into(), Value::Str(receipt.get_str("timestamp"))),
        ("surface".into(), Value::Str(result.get_str("surface"))),
        ("version".into(), Value::Str(receipt.get_str("schema_version"))),
        ("inputs".into(), receipt.get("inputs").cloned().unwrap_or(Value::Map(vec![]))),
        ("outputs".into(), receipt.get("outputs").cloned().unwrap_or(Value::Map(vec![]))),
        ("warnings".into(), receipt.get("warnings").cloned().unwrap_or(Value::List(vec![]))),
        ("validation".into(), validation),
        ("receipt_hash".into(), Value::Str(receipt.get_str("receipt_hash"))),
    ]);
    let meta_path = root_path.join("metadata").join(format!("{receipt_id}.meta.json"));
    let _ = fs::write(&meta_path, dump(&meta));
    written.push(("metadata".into(), Value::Str(meta_path.display().to_string())));
    if result.get_str("action") == "qa" {
        let qa_path = root_path.join("qa").join(format!("{artifact_id}.qa.json"));
        let _ = fs::write(&qa_path, dump(&envelope));
        written.push(("qa".into(), Value::Str(qa_path.display().to_string())));
    }
    let action = result.get_str("action");
    if result.get_str("surface") == "video" && matches!(action.as_str(), "shot" | "sequence" | "timeline") {
        let timeline_path = root_path.join("timeline").join(format!("{artifact_id}.json"));
        let payload = artifact.get("payload").cloned().unwrap_or(Value::Map(vec![]));
        let _ = fs::write(&timeline_path, dump(&payload));
        written.push(("timeline".into(), Value::Str(timeline_path.display().to_string())));
    }
    if write_document {
        if let Some(Value::Str(doc)) = result.get("document_markdown") {
            let doc_path = root_path.join("artifacts").join(format!("{artifact_id}.md"));
            let _ = fs::write(&doc_path, doc);
            written.push(("document".into(), Value::Str(doc_path.display().to_string())));
        }
    }
    Value::Map(written)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") {
        return;
    }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let write_document = !matches!(payload.get("write_document"), Some(Value::Bool(false)));
    let written = write_artifact_tree(
        payload.get("result").unwrap_or(&Value::Map(vec![])),
        &payload.get_str("root"),
        write_document,
    );
    println!("{}", dumps_indent2(&written));
}
