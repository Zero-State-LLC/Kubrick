include!("../common.rs");

fn list_strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::List(items)) => items.iter().map(|x| match x {
            Value::Str(s) => s.clone(),
            other => other.get_str(""),
        }).collect(),
        _ => vec![],
    }
}

fn translate(graph: &Value, mode: &str) -> Value {
    let empty = Value::Map(vec![]);
    let validation = graph.get("validation").unwrap_or(&empty);
    if validation.get_str("status") != "VALID" {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("reason_vector".into(), Value::List(vec![Value::Str("GRAPH_NOT_VALID".into())])),
            ("validation".into(), validation.clone()),
        ]);
    }
    let mut nodes: Vec<(String, Value)> = Vec::new();
    if let Some(Value::List(ns)) = graph.get("nodes") {
        for n in ns {
            nodes.push((n.get_str("id"), n.clone()));
        }
    }
    let mut sites = graph.get("convergence_sites").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    sites.sort_by(|a, b| {
        let pa = match a.get("mask_priority") { Some(Value::Float(n)) => *n, Some(Value::Int(n)) => *n as f64, _ => 0.0 };
        let pb = match b.get("mask_priority") { Some(Value::Float(n)) => *n, Some(Value::Int(n)) => *n as f64, _ => 0.0 };
        pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal)
    });
    let layers = graph.get("layers").unwrap_or(&empty);
    let geometry = list_strings(layers.get("layout_geometry"));
    let semantics = list_strings(layers.get("semantics_function"));
    let attributes = list_strings(layers.get("attributes_states"));
    let mut convergence = Vec::new();
    for site in &sites {
        let mut forms = Vec::new();
        if let Some(Value::List(ids)) = site.get("node_ids") {
            for id in ids {
                let key = match id { Value::Str(s) => s.clone(), _ => String::new() };
                if let Some((_, node)) = nodes.iter().find(|(i, _)| i == &key) {
                    forms.push(node.get_str("observed_form"));
                }
            }
        }
        let effect = match site.get("observable_effect") {
            Some(v) => py_str(v),
            None => "None".into(),
        };
        convergence.push(format!("{}: {}", effect, forms.join(" / ")));
    }
    let mut state_diffs = Vec::new();
    for (_, n) in &nodes {
        state_diffs.push(format!("{}: {} -> {}", n.get_str("observed_form"), n.get_str("initial_state"), n.get_str("target_state")));
    }
    let light: Vec<String> = attributes.iter().filter(|x| {
        let l = x.to_lowercase();
        ["light", "shadow", "glow", "exposure", "color"].iter().any(|k| l.contains(k))
    }).cloned().collect();
    let material: Vec<String> = attributes.iter().filter(|x| !light.contains(x)).cloned().collect();
    let mut prompt_parts = Vec::new();
    if !geometry.is_empty() { prompt_parts.push(format!("Geometry: {}", geometry.join("; "))); }
    if !light.is_empty() { prompt_parts.push(format!("Light: {}", light.join("; "))); }
    if !material.is_empty() { prompt_parts.push(format!("Material/state: {}", material.join("; "))); }
    if !convergence.is_empty() { prompt_parts.push(format!("Convergence: {}", convergence.join("; "))); }
    let residue = list_strings(graph.get("residue"));
    if !residue.is_empty() { prompt_parts.push(format!("Residue: {}", residue.join("; "))); }
    Value::Map(vec![
        ("status".into(), Value::Str("TRANSLATED".into())),
        ("mode".into(), Value::Str(mode.into())),
        ("graph_id".into(), graph.get("graph_id").cloned().unwrap_or(Value::Null)),
        ("audience_prompt".into(), Value::Str(prompt_parts.join(". "))),
        ("geometry".into(), Value::List(geometry.into_iter().map(Value::Str).collect())),
        ("light".into(), Value::List(light.into_iter().map(Value::Str).collect())),
        ("material".into(), Value::List(material.into_iter().map(Value::Str).collect())),
        ("state_differentials".into(), Value::List(state_diffs.into_iter().map(Value::Str).collect())),
        ("convergence".into(), Value::List(convergence.into_iter().map(Value::Str).collect())),
        ("residue".into(), graph.get("residue").cloned().unwrap_or(Value::List(vec![]))),
        ("private_semantics".into(), if mode == "diagnostic" { Value::List(semantics.into_iter().map(Value::Str).collect()) } else { Value::List(vec![]) }),
    ])
}

fn main() {
    let args = args();
    let graph_path = match flag_value(&args, "--graph") {
        Some(v) => v,
        None => {
            eprintln!("translate_motif_graph.py: error: the following arguments are required: --graph");
            std::process::exit(2);
        }
    };
    let mode = flag_value(&args, "--mode").unwrap_or_else(|| "single-frame".into());
    let graph = load_mapping_file(&graph_path).unwrap_or(Value::Map(vec![]));
    let out = translate(&graph, &mode);
    let text = yaml_safe_dump(&out);
    if let Some(path) = flag_value(&args, "--output") {
        let _ = write_text(&path, &text);
    } else {
        print!("{text}");
        println!();
    }
    std::process::exit(if out.get_str("status") == "TRANSLATED" { 0 } else { 1 });
}
