include!("../common.rs");

fn truthy_or<'a>(brief: &'a Value, key: &str) -> Option<&'a Value> {
    match brief.get(key) {
        Some(v) if v.truthy() => Some(v),
        _ => None,
    }
}

fn complete_surface(brief: &Value) -> Value {
    let empty = Value::Map(vec![]);
    let supplied = match brief.get("surface_output") {
        Some(v) if v.truthy() => v,
        _ => &empty,
    };
    let convergence_default = brief.get("convergence_effect").cloned().unwrap_or(Value::Str("relation becomes materially visible".into()));
    let pick = |key: &str, fallback: Value| -> Value {
        if let Some(v) = supplied.get(key) { v.clone() } else { brief.get(key).cloned().unwrap_or(fallback) }
    };
    let light = if let Some(v) = supplied.get("light") {
        v.clone()
    } else if let Some(v) = brief.get("light") {
        v.clone()
    } else {
        brief.get("lighting").cloned().unwrap_or(Value::List(vec![]))
    };
    let material = if let Some(v) = supplied.get("material") {
        v.clone()
    } else if let Some(v) = brief.get("material") {
        v.clone()
    } else {
        brief.get("materials").cloned().unwrap_or(Value::List(vec![]))
    };
    Value::Map(vec![
        ("audience_prompt".into(), pick("audience_prompt", Value::Str(String::new()))),
        ("geometry".into(), pick("geometry", Value::List(vec![]))),
        ("light".into(), light),
        ("material".into(), material),
        ("state_differentials".into(), pick("state_differentials", Value::List(vec![]))),
        ("convergence".into(), if let Some(v) = supplied.get("convergence") { v.clone() } else { Value::List(vec![convergence_default]) }),
        ("residue".into(), pick("residue", Value::List(vec![]))),
    ])
}

fn carried(brief: &Value) -> Vec<(String, Value)> {
    let keys = ["character_locks", "production_constraints", "aspect_ratio", "characters", "props"];
    let mut out = Vec::new();
    for key in keys {
        if let Some(value) = brief.get(key) {
            let empty = matches!(value, Value::Null)
                || matches!(value, Value::Str(s) if s.is_empty())
                || matches!(value, Value::List(v) if v.is_empty());
            if !empty {
                out.push((key.to_string(), value.clone()));
            }
        }
    }
    if !out.iter().any(|(k, _)| k == "aspect_ratio") {
        if let Some(Value::Str(alias)) = brief.get("aspectRatio") {
            if !alias.trim().is_empty() {
                out.push(("aspect_ratio".into(), Value::Str(alias.trim().to_string())));
            }
        }
    }
    out
}

fn build_structured_packet(brief: &Value, graph: &Value, selected: &str) -> Value {
    let channels = if let Some(v) = truthy_or(brief, "symbolic_channels") {
        v.clone()
    } else {
        Value::Map(vec![
            ("diegetic".into(), brief.get("diegetic_channel").cloned().unwrap_or(Value::List(vec![]))),
            ("dramaturgical".into(), brief.get("dramaturgical_channel").cloned().unwrap_or(Value::List(vec![]))),
            ("cinematic".into(), brief.get("cinematic_channel").cloned().unwrap_or(Value::List(vec![]))),
        ])
    };
    let motifs = if let Some(v) = truthy_or(brief, "motifs") {
        v.clone()
    } else {
        default_motifs(brief, graph, selected)
    };
    let mut cultural = brief.get("cultural_sources").cloned().unwrap_or(Value::List(vec![]));
    if !cultural.truthy() {
        if let Some(ctx) = brief.get("cultural_context") {
            if ctx.truthy() {
                cultural = Value::List(vec![Value::Map(vec![
                    ("source".into(), ctx.clone()),
                    ("boundary".into(), brief.get("cultural_boundary").cloned().unwrap_or(Value::Str("project-specific transfer only; no universal equivalence".into()))),
                ])]);
            }
        }
    }
    let actions = if let Some(v) = truthy_or(brief, "causal_actions") {
        v.clone()
    } else {
        let mut items = Vec::new();
        if let Some(Value::List(edges)) = graph.get("edges") {
            for edge in edges {
                if let Some(t) = edge.get("transformation") {
                    if t.truthy() {
                        items.push(t.clone());
                    }
                }
            }
        }
        Value::List(items)
    };
    Value::Map(vec![
        ("dramatic_function".into(), brief.get("dramatic_problem").cloned().unwrap_or(Value::Str("transform pressure".into()))),
        ("causal_actions".into(), actions),
        ("motifs".into(), motifs),
        ("channels".into(), channels),
        ("convergence_sites".into(), convergence_sites(brief, graph)),
        ("cultural_sources".into(), cultural),
        ("interpretation_claims".into(), brief.get("interpretation_claims").cloned().unwrap_or(Value::List(vec![]))),
        ("production_constraints".into(), brief.get("production_constraints").cloned().unwrap_or(Value::List(vec![]))),
    ])
}

fn default_motifs(brief: &Value, graph: &Value, selected: &str) -> Value {
    let edges = graph.get("edges").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let has_edges = !edges.is_empty();
    let mut padded = edges.clone();
    padded.push(Value::Map(vec![]));
    let nodes = graph.get("nodes").and_then(|v| v.as_list()).cloned().unwrap_or_default();
    let mut motifs = Vec::new();
    for (node, edge) in nodes.iter().zip(padded.iter()) {
        let consequence = if has_edges {
            edge.get("transformation").cloned().unwrap_or(Value::Str(String::new()))
        } else {
            Value::Str("state changes".into())
        };
        motifs.push(Value::Map(vec![
            ("motif_id".into(), Value::Str(selected.into())),
            ("dramatic_function".into(), brief.get("dramatic_problem").cloned().unwrap_or(Value::Str("transform pressure".into()))),
            ("observed_form".into(), node.get("observed_form").cloned().unwrap_or(Value::Str(String::new()))),
            ("recurrences".into(), Value::List(vec![Value::Map(vec![
                ("state".into(), node.get("initial_state").cloned().unwrap_or(Value::Str("present".into()))),
                ("mutation".into(), node.get("target_state").cloned().unwrap_or(Value::Str("transformed".into()))),
                ("consequence".into(), consequence),
            ])])),
        ]));
    }
    Value::List(motifs)
}

fn convergence_sites(brief: &Value, graph: &Value) -> Value {
    let mut sites = Vec::new();
    if let Some(Value::List(items)) = graph.get("convergence_sites") {
        for site in items {
            let functions = match site.get("functions") {
                Some(v) if v.truthy() => v.clone(),
                _ => Value::List(vec![
                    site.get("observable_effect").cloned().unwrap_or(Value::Str(String::new())),
                    brief.get("desired_state_change").cloned().unwrap_or(Value::Str("transformed".into())),
                ]),
            };
            sites.push(Value::Map(vec![
                ("site_id".into(), site.get("site_id").cloned().unwrap_or(Value::Null)),
                ("functions".into(), functions),
            ]));
        }
    }
    Value::List(sites)
}

fn fallback_forms(brief: &Value, selected: &str) -> Value {
    let mut out = Vec::new();
    if let Some(Value::List(items)) = brief.get("observable_evidence") {
        for (index, value) in items.iter().take(3).enumerate() {
            out.push(Value::Map(vec![
                ("id".into(), Value::Str(format!("observed_{}", index + 1))),
                ("kind".into(), Value::Str("motif".into())),
                ("observed_form".into(), Value::Str(py_str(value))),
                ("initial_state".into(), Value::Str("present".into())),
                ("target_state".into(), brief.get("desired_state_change").cloned().unwrap_or(Value::Str("mutated".into()))),
                ("provenance_label".into(), Value::Str("OBSERVED".into())),
                ("pattern_links".into(), Value::List(vec![Value::Str(selected.into())])),
            ]));
        }
    }
    Value::List(out)
}

fn default_relations(brief: &Value, forms: &Value) -> Value {
    let list = forms.as_list().cloned().unwrap_or_default();
    let source = list.first().and_then(|f| f.get("id")).cloned().unwrap_or(Value::Str("observed_1".into()));
    let target = list.get(1).and_then(|f| f.get("id")).cloned().unwrap_or(Value::Str("observed_2".into()));
    Value::List(vec![Value::Map(vec![
        ("source".into(), source),
        ("target".into(), target),
        ("relation".into(), Value::Str("opposes".into())),
        ("pressure".into(), Value::Float(0.7)),
        ("transformation".into(), brief.get("desired_state_change").cloned().unwrap_or(Value::Str("relation changes".into()))),
    ])])
}

fn graph_spec(brief: &Value, forms: &Value, relations: &Value) -> Value {
    let layers = Value::Map(vec![
        ("layout_geometry".into(), brief.get("geometry").cloned().unwrap_or(Value::List(vec![]))),
        ("semantics_function".into(), Value::List(vec![brief.get("dramatic_problem").cloned().unwrap_or(Value::Str(String::new()))])),
        ("attributes_states".into(), brief.get("state_differentials").cloned().unwrap_or(Value::List(vec![]))),
    ]);
    let digest = sha256_hex(dumps_sorted(brief).as_bytes());
    let form_list = forms.as_list().cloned().unwrap_or_default();
    let default_sites = Value::List(vec![Value::Map(vec![
        ("site_id".into(), Value::Str("primary".into())),
        ("node_ids".into(), Value::List(vec![
            form_list.first().and_then(|f| f.get("id")).cloned().unwrap_or(Value::Null),
            form_list.get(1).and_then(|f| f.get("id")).cloned().unwrap_or(Value::Null),
        ])),
        ("edge_ids".into(), Value::List(vec![Value::Int(0)])),
        ("observable_effect".into(), brief.get("convergence_effect").cloned().unwrap_or(Value::Str("relation becomes materially visible".into()))),
        ("mask_priority".into(), Value::Float(0.9)),
    ])]);
    let mut spec = vec![
        ("graph_id".into(), Value::Str(digest[..16].to_string())),
        ("symbolic_intent".into(), Value::Map(vec![
            ("dramatic_function".into(), brief.get("dramatic_problem").cloned().unwrap_or(Value::Str("transform pressure".into()))),
            ("emotional_force".into(), brief.get("character_pressure").cloned().unwrap_or(Value::Str("pressure".into()))),
            ("desired_state_change".into(), brief.get("desired_state_change").cloned().unwrap_or(Value::Str("transformed".into()))),
        ])),
        ("observed_forms".into(), forms.clone()),
        ("relations".into(), relations.clone()),
        ("layers".into(), brief.get("layers").cloned().unwrap_or(layers)),
        ("convergence_sites".into(), brief.get("convergence_sites").cloned().unwrap_or(default_sites)),
        ("residue".into(), brief.get("residue").cloned().unwrap_or(Value::List(vec![]))),
        ("surface_output".into(), complete_surface(brief)),
    ];
    for (k, v) in carried(brief) {
        spec.push((k, v));
    }
    Value::Map(spec)
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let call = flag_value(&args, "--call").unwrap_or_else(|| "complete_surface".into());
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let brief = payload.get("brief").cloned().unwrap_or(payload.clone());
    let result = match call.as_str() {
        "complete_surface" => complete_surface(&brief),
        "fallback_forms" => fallback_forms(&brief, &payload.get_str("selected")),
        "default_relations" => default_relations(&brief, payload.get("forms").unwrap_or(&Value::List(vec![]))),
        "build_structured_packet" => build_structured_packet(&brief, payload.get("graph").unwrap_or(&Value::Map(vec![])), &payload.get_str("selected")),
        "graph_spec" => graph_spec(&brief, payload.get("forms").unwrap_or(&Value::List(vec![])), payload.get("relations").unwrap_or(&Value::List(vec![]))),
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
