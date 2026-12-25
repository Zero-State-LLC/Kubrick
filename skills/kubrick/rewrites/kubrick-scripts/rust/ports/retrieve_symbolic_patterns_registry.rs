include!("../common.rs");
include!("../path_safety.rs");
include!("../yaml_print.rs");
use std::io::Read;

const CORPUS_VERSION: &str = "0.11.5";
const ROUTE_MATCH_BONUS: f64 = 0.08;
const STRONG_DEFAULT_BONUS: f64 = 0.03;
const SELECTION_POLICY: &str = "stopwords-v2+min-dramatic-fit-0.15+primary-first";
const STRUCTURAL_FLOOR: f64 = 0.40;
const FIT_PROBABILITY_FLOOR: f64 = 0.6;
const MAX_FIT_SHARE: f64 = 0.2;
const PRIMARY_FIT_PROBABILITY: f64 = 0.75;

fn sibling(name: &str) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(name);
            if candidate.is_file() { return candidate; }
        }
    }
    PathBuf::from("/tmp/kubrick-rewrite-bin").join(name)
}

fn call_base(call: &str, payload: &Value) -> Value {
    let output = std::process::Command::new(sibling("retrieve_symbolic_patterns"))
        .args(["--call", call, "--json", &dumps_indent2(payload)])
        .output()
        .unwrap_or_else(|_| { eprintln!("registry retrieval could not run retrieve_symbolic_patterns"); std::process::exit(1); });
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        std::process::exit(output.status.code().unwrap_or(1));
    }
    parse_json(String::from_utf8_lossy(&output.stdout).trim()).unwrap_or(Value::Null)
}

fn out_dir(parts: &[&str]) -> PathBuf {
    let mut args = vec!["--call".to_string(), "kubrick_out_dir".to_string()];
    args.extend(parts.iter().map(|p| (*p).to_string()));
    let output = std::process::Command::new(sibling("artifact_paths")).args(&args).output()
        .unwrap_or_else(|_| std::process::exit(1));
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        std::process::exit(output.status.code().unwrap_or(4));
    }
    PathBuf::from(String::from_utf8_lossy(&output.stdout).trim())
}

fn write_artifact(dir: &Path, name: &str, payload: &str) -> PathBuf {
    let output = std::process::Command::new(sibling("artifact_paths"))
        .args(["--call", "write_json_artifact", "--dir", &dir.display().to_string(), "--name", name, "--payload", payload])
        .output()
        .unwrap_or_else(|_| std::process::exit(1));
    if !output.status.success() {
        let _ = io::stderr().write_all(&output.stderr);
        std::process::exit(output.status.code().unwrap_or(4));
    }
    PathBuf::from(String::from_utf8_lossy(&output.stdout).trim())
}

fn py_round4(value: f64) -> f64 {
    let scaled = value * 10000.0;
    let floor = scaled.floor();
    let frac = scaled - floor;
    let rounded = if (frac - 0.5).abs() < 1e-8 {
        if (floor as i64) % 2 == 0 { floor } else { floor + 1.0 }
    } else if frac > 0.5 { floor + 1.0 } else { floor };
    rounded / 10000.0
}

fn json_escape_ascii(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 || (c as u32) > 126 => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) { out.push_str(&format!("\\u{unit:04x}")); }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn canonical_json(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => format!("[{}]", items.iter().map(canonical_json).collect::<Vec<_>>().join(",")),
        Value::Map(items) => {
            let mut keys: Vec<_> = items.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            format!("{{{}}}", keys.iter().map(|(k, val)| format!("{}:{}", json_escape_ascii(k), canonical_json(val))).collect::<Vec<_>>().join(","))
        }
    }
}

fn dumps_receipt(v: &Value) -> String { dumps_indent_ascii(v, 0) }

fn dumps_indent_ascii(v: &Value, level: usize) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => json_escape_ascii(s),
        Value::List(items) => {
            if items.is_empty() { return "[]".into(); }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&dumps_indent_ascii(item, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push(']');
            out
        }
        Value::Map(items) => {
            if items.is_empty() { return "{}".into(); }
            let mut out = String::from("{\n");
            for (i, (k, val)) in items.iter().enumerate() {
                out.push_str(&" ".repeat(2 * (level + 1)));
                out.push_str(&json_escape_ascii(k));
                out.push_str(": ");
                out.push_str(&dumps_indent_ascii(val, level + 1));
                if i + 1 < items.len() { out.push(','); }
                out.push('\n');
            }
            out.push_str(&" ".repeat(2 * level));
            out.push('}');
            out
        }
    }
}

fn load_path(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|_| emit_missing_brief(&path.display().to_string()));
    if path.extension().and_then(|s| s.to_str()) == Some("json") {
        parse_json(&text).unwrap_or(Value::Map(vec![]))
    } else {
        parse_yaml(&text).unwrap_or(Value::Map(vec![]))
    }
}

fn tokens(value: &Value) -> Vec<String> {
    call_base("tokens", &Value::Map(vec![("value".into(), value.clone())]))
        .as_list().cloned().unwrap_or_default().into_iter().map(|v| py_str(&v)).collect()
}

fn route_registry() -> (Vec<(String, Vec<String>)>, Vec<String>) {
    let path = skill_root().join("references/executable-corpus-registry.yaml");
    let registry = parse_yaml(&fs::read_to_string(path).unwrap_or_default()).unwrap_or(Value::Map(vec![]));
    let mut routes = Vec::new();
    if let Some(Value::Map(items)) = registry.get("default_routes") {
        for (route, ids) in items {
            let list = match ids {
                Value::List(values) => values.iter().map(py_str).collect(),
                _ => vec![],
            };
            routes.push((route.clone(), list));
        }
    }
    let strong = match registry.get("strong_defaults") {
        Some(Value::List(values)) => values.iter().map(py_str).collect(),
        _ => vec![],
    };
    (routes, strong)
}

fn route_matches(brief: &Value, routes: &[(String, Vec<String>)]) -> Vec<String> {
    let fields = Value::List(vec![
        brief.get("dramatic_problem").cloned().unwrap_or(Value::Str(String::new())),
        brief.get("desired_state_change").cloned().unwrap_or(Value::Str(String::new())),
        brief.get("symbolic_intent").cloned().unwrap_or(Value::Str(String::new())),
        brief.get("requested_domains").cloned().unwrap_or(Value::List(vec![])),
        brief.get("preferred_encoding_vectors").cloned().unwrap_or(Value::List(vec![])),
    ]);
    let query = tokens(&fields);
    let mut matched = Vec::new();
    for (route, _) in routes {
        let overlap = tokens(&Value::Str(route.clone()));
        if overlap.iter().any(|t| query.iter().any(|q| q == t)) {
            matched.push(route.clone());
        }
    }
    matched.sort();
    matched
}

fn cache_key(brief: &Value, ledger: &Value) -> String {
    let payload = Value::Map(vec![
        ("algorithm".into(), Value::Str(CORPUS_VERSION.into())),
        ("policy".into(), Value::Str(SELECTION_POLICY.into())),
        ("brief".into(), brief.clone()),
        ("ledger".into(), ledger.clone()),
    ]);
    sha256_hex(canonical_json(&payload).as_bytes())[..24].to_string()
}

fn score_with_registry(pattern: &Value, brief: &Value, ledger: &Value, routes: &[(String, Vec<String>)], matched: &[String], strong: &[String]) -> Value {
    let mut scored = call_base("score_pattern", &Value::Map(vec![
        ("pattern".into(), pattern.clone()),
        ("brief".into(), brief.clone()),
        ("ledger".into(), ledger.clone()),
    ]));
    let pid = scored.get("pattern_id").map(py_str).unwrap_or_default();
    let mut direct: Vec<String> = matched.iter().filter(|route| {
        routes.iter().any(|(name, ids)| name == *route && ids.iter().any(|id| id == &pid))
    }).cloned().collect();
    direct.sort();
    let bonus = (if direct.is_empty() { 0.0 } else { ROUTE_MATCH_BONUS }) + if strong.iter().any(|id| id == &pid) { STRONG_DEFAULT_BONUS } else { 0.0 };
    let base = match scored.get("total_score") { Some(Value::Float(n)) => *n, Some(Value::Int(n)) => *n as f64, _ => 0.0 };
    if let Value::Map(map) = &mut scored {
        map_set(map, "base_score", Value::Float(base));
        map_set(map, "route_matches", Value::List(direct.into_iter().map(Value::Str).collect()));
        map_set(map, "route_bonus", if bonus == 0.0 { Value::Int(0) } else { Value::Float(py_round4(bonus)) });
        map_set(map, "strong_default", Value::Bool(strong.iter().any(|id| id == &pid)));
        map_set(map, "total_score", Value::Float(py_round4((base + bonus).min(1.0))));
    }
    scored
}

fn gap_report(brief: &Value, ranked: &[Value], matched: &[String], routes: &[(String, Vec<String>)]) -> Value {
    let mut report = call_base("gap_report", &Value::Map(vec![
        ("brief".into(), brief.clone()),
        ("ranked".into(), Value::List(ranked.to_vec())),
    ]));
    if let Value::Map(map) = &mut report {
        map_set(map, "matched_registry_routes", Value::List(matched.iter().cloned().map(Value::Str).collect()));
        map_set(map, "route_candidate_counts", Value::Map(matched.iter().map(|route| {
            let count = routes.iter().find(|(name, _)| name == route).map(|(_, ids)| ids.len()).unwrap_or(0);
            (route.clone(), Value::Int(count as i64))
        }).collect()));
        if matched.is_empty() {
            let mut weak = match map.iter().find(|(k, _)| k == "weak_dimensions").map(|(_, v)| v.clone()) {
                Some(Value::List(items)) => items,
                _ => vec![],
            };
            if !weak.iter().any(|v| v.as_str() == Some("registry_route")) {
                weak.push(Value::Str("registry_route".into()));
            }
            map_set(map, "weak_dimensions", Value::List(weak));
        }
    }
    report
}

fn utc_timestamp() -> String {
    let output = std::process::Command::new(sibling("provenance")).args(["--call", "utc_timestamp", "--json", "{}"]).output();
    output.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn lexical_receipt(brief: &Value, ranked: &[Value], ledger: &Value, matched: &[String], routes: &[(String, Vec<String>)]) -> Value {
    let fields = call_base("selection_fields", &Value::Map(vec![
        ("ranked".into(), Value::List(ranked.to_vec())),
        ("ledger".into(), ledger.clone()),
    ]));
    let mut inner = vec![
        ("request_hash".into(), Value::Str(cache_key(brief, ledger))),
        ("algorithm".into(), Value::Str("registry-aware-v1".into())),
        ("corpus_version".into(), Value::Str(CORPUS_VERSION.into())),
        ("timestamp".into(), Value::Str(utc_timestamp())),
    ];
    if let Some(map) = fields.as_map() { inner.extend(map.clone()); }
    inner.push(("pattern_gap_report".into(), gap_report(brief, ranked, matched, routes)));
    inner.push(("matched_registry_routes".into(), Value::List(matched.iter().cloned().map(Value::Str).collect())));
    inner.push(("ledger_snapshot".into(), ledger.clone()));
    inner.push(("brief".into(), brief.clone()));
    Value::Map(vec![("retrieval_receipt".into(), Value::Map(inner))])
}

fn brief_sha256(brief: &Value) -> String {
    sha256_hex(canonical_json(brief).as_bytes())
}

fn load_recorded(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|_| emit_missing_fit(&path.display().to_string()));
    let loaded = parse_yaml(&text).unwrap_or(Value::Null);
    let Some(Value::List(rows)) = loaded.get("recordings") else {
        eprintln!("ValueError: {} has no recordings list", path.display());
        std::process::exit(1);
    };
    let mut found = Vec::new();
    for row in rows {
        if row.as_map().is_none() {
            eprintln!("ValueError: {} has a recording that is not a mapping", path.display());
            std::process::exit(1);
        }
        let key = row.get("brief_sha256").map(py_str).unwrap_or_default().trim().to_string();
        let Some(Value::Map(verdicts)) = row.get("verdicts") else {
            eprintln!("ValueError: {} recording needs brief_sha256 and verdicts", path.display());
            std::process::exit(1);
        };
        if key.is_empty() {
            eprintln!("ValueError: {} recording needs brief_sha256 and verdicts", path.display());
            std::process::exit(1);
        }
        let mut clean = Vec::new();
        for (pattern_id, verdict) in verdicts {
            let word = py_str(verdict).trim().to_lowercase();
            if !["fit", "weak", "none"].contains(&word.as_str()) {
                eprintln!("ValueError: {}: {pattern_id} verdict {} is not fit/weak/none", path.display(), py_repr_local(verdict));
                std::process::exit(1);
            }
            clean.push((pattern_id.clone(), Value::Str(word)));
        }
        let mut probs = Vec::new();
        if let Some(Value::Map(raw)) = row.get("fit_probability") {
            for (pattern_id, value) in raw {
                match value {
                    Value::Int(n) => probs.push((pattern_id.clone(), Value::Float(*n as f64))),
                    Value::Float(n) => probs.push((pattern_id.clone(), Value::Float(*n))),
                    _ => {}
                }
            }
        }
        found.push((key, Value::Map(vec![
            ("verdicts".into(), Value::Map(clean)),
            ("probabilities".into(), Value::Map(probs)),
        ])));
    }
    Value::Map(found)
}

fn py_repr_local(v: &Value) -> String {
    match v {
        Value::Str(s) => format!("'{}'", s.replace('\'', "\\'")),
        other => py_str(other),
    }
}

fn as_score(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Int(n)) => *n as f64,
        Some(Value::Float(n)) => *n,
        _ => 0.0,
    }
}

fn apply_fit(receipt: &mut Value, ranked: &[Value], recording: Option<&Value>) {
    let mut chosen: Vec<Value> = Vec::new();
    let mut reason = Some("JEV_FIT_UNAVAILABLE".to_string());
    let mut verdicts: Option<Vec<(String, String)>> = None;
    let mut probs: Vec<(String, f64)> = Vec::new();
    if let Some(recording) = recording {
        let raw = recording.get("verdicts").and_then(|v| v.as_map()).cloned().unwrap_or_default();
        if let Some(Value::Map(items)) = recording.get("probabilities") {
            for (k, v) in items { probs.push((k.clone(), as_score(Some(v)))); }
        }
        let mut screened = Vec::new();
        let mut fit_count = 0;
        for (pattern_id, verdict) in &raw {
            let word = py_str(verdict);
            let normalized = word.trim().to_lowercase();
            if normalized == "fit" {
                if let Some((_, prob)) = probs.iter().find(|(k, _)| k == pattern_id) {
                    if *prob < FIT_PROBABILITY_FLOOR {
                        screened.push((pattern_id.clone(), "weak".to_string()));
                        continue;
                    }
                }
            }
            screened.push((pattern_id.clone(), word.clone()));
            if normalized == "fit" { fit_count += 1; }
        }
        let cap = ((ranked.len() as f64) * MAX_FIT_SHARE) as i64;
        let cap = cap.max(1);
        verdicts = Some(screened.clone());
        reason = if fit_count > cap { Some("JEV_FIT_TOO_BROAD".into()) } else { None };
        if reason.is_none() {
            let mut eligible = Vec::new();
            let mut any_fit = false;
            for item in ranked {
                let pid = item.get("pattern_id").and_then(|v| v.as_str()).unwrap_or("");
                let verdict = screened.iter().find(|(k, _)| k == pid).map(|(_, v)| v.as_str()).unwrap_or("none");
                if verdict.trim().to_lowercase() != "fit" { continue; }
                any_fit = true;
                if as_score(item.get("total_score")) >= STRUCTURAL_FLOOR { eligible.push(item.clone()); }
            }
            if eligible.is_empty() {
                reason = Some(if any_fit { "JEV_FIT_BELOW_FLOOR".into() } else { "JEV_FIT_NONE".into() });
            } else {
                eligible.sort_by(|a, b| {
                    let sa = as_score(a.get("total_score"));
                    let sb = as_score(b.get("total_score"));
                    sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal).then_with(|| {
                        let pa = a.get("pattern_id").and_then(|v| v.as_str()).and_then(|id| probs.iter().find(|(k, _)| k == id).map(|(_, p)| *p)).unwrap_or(0.0);
                        let pb = b.get("pattern_id").and_then(|v| v.as_str()).and_then(|id| probs.iter().find(|(k, _)| k == id).map(|(_, p)| *p)).unwrap_or(0.0);
                        pb.partial_cmp(&pa).unwrap_or(std::cmp::Ordering::Equal)
                    })
                });
                let primary_id = eligible[0].get("pattern_id").and_then(|v| v.as_str()).unwrap_or("");
                if let Some((_, prob)) = probs.iter().find(|(k, _)| k == primary_id) {
                    if *prob < PRIMARY_FIT_PROBABILITY {
                        reason = Some("JEV_FIT_PRIMARY_MARGINAL".into());
                        eligible.clear();
                    }
                }
                if reason.is_none() {
                    chosen = eligible.into_iter().take(3).collect();
                }
            }
        }
    }
    let primary = chosen.first().cloned();
    let supporting = chosen.iter().skip(1).cloned().collect::<Vec<_>>();
    let ranking = call_base("receipt_ranking", &Value::Map(vec![
        ("ranked".into(), Value::List(ranked.to_vec())),
        ("primary".into(), primary.clone().unwrap_or(Value::Null)),
        ("supporting".into(), Value::List(supporting.clone())),
    ]));
    if let Value::Map(map) = receipt {
        if let Some((_, Value::Map(inner))) = map.iter_mut().find(|(k, _)| k == "retrieval_receipt") {
            let lexical = inner.iter().find(|(k, _)| k == "selected_primary_grammar").map(|(_, v)| v.clone()).unwrap_or(Value::Null);
            map_set(inner, "selected_primary_grammar", primary.as_ref().and_then(|p| p.get("pattern_id").cloned()).unwrap_or(Value::Null));
            map_set(inner, "selected_supporting_grammars", Value::List(supporting.iter().filter_map(|i| i.get("pattern_id").cloned()).collect()));
            map_set(inner, "ranked_patterns", ranking);
            map_set(inner, "confidence", primary.as_ref().and_then(|p| p.get("total_score").cloned()).unwrap_or(Value::Float(0.0)));
            map_set(inner, "status", Value::Str(if primary.is_some() { "SELECTED".into() } else { "NOT_COMPUTABLE".into() }));
            if primary.is_some() {
                map_set(inner, "reason_vector", Value::List(vec![]));
            } else {
                let mut kept = match inner.iter().find(|(k, _)| k == "reason_vector").map(|(_, v)| v.clone()) {
                    Some(Value::List(items)) => items.into_iter().map(|v| py_str(&v)).collect::<Vec<_>>(),
                    _ => vec![],
                };
                let mut reasons = vec![reason.unwrap_or_else(|| "JEV_FIT_UNAVAILABLE".into())];
                reasons.append(&mut kept);
                map_set(inner, "reason_vector", Value::List(reasons.into_iter().map(Value::Str).collect()));
            }
            let fit_count = verdicts.as_ref().map(|items| items.iter().filter(|(_, v)| v.trim().eq_ignore_ascii_case("fit")).count()).unwrap_or(0);
            let primary_verdict = primary.as_ref().and_then(|p| p.get("pattern_id")).map(py_str).and_then(|id| {
                verdicts.as_ref().and_then(|items| items.iter().find(|(k, _)| k == &id).map(|(_, v)| Value::Str(v.clone())))
            }).unwrap_or(Value::Null);
            map_set(inner, "fit_judge", Value::Map(vec![
                ("source".into(), Value::Str("recorded".into())),
                ("structural_floor".into(), Value::Float(STRUCTURAL_FLOOR)),
                ("fit_probability_floor".into(), Value::Float(FIT_PROBABILITY_FLOOR)),
                ("max_fit_share".into(), Value::Float(MAX_FIT_SHARE)),
                ("primary_fit_probability".into(), Value::Float(PRIMARY_FIT_PROBABILITY)),
                ("fit_count".into(), Value::Int(fit_count as i64)),
                ("lexical_primary".into(), lexical),
                ("primary_verdict".into(), primary_verdict),
            ]));
        }
    }
}

fn help_text() -> &'static str {
    "usage: retrieve_symbolic_patterns_registry.py [-h] [--brief BRIEF]\n                                              [--no-cache] [--gap-report-only]\n                                              [--show-routes]\n                                              [--fit-verdicts FIT_VERDICTS]\n\noptions:\n  -h, --help            show this help message and exit\n  --brief BRIEF\n  --no-cache\n  --gap-report-only\n  --show-routes\n  --fit-verdicts FIT_VERDICTS\n                        recorded Jev fit verdicts (#91); turns on the fit\n                        judge and skips the cache\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("usage: retrieve_symbolic_patterns_registry.py [-h] [--brief BRIEF]\n                                              [--no-cache] [--gap-report-only]\n                                              [--show-routes]\n                                              [--fit-verdicts FIT_VERDICTS]\n");
    eprintln!("retrieve_symbolic_patterns_registry.py: error: {message}");
    std::process::exit(2);
}

fn emit_missing_brief(path: &str) -> ! {
    emit_missing(path, true)
}

fn emit_missing_fit(path: &str) -> ! {
    emit_missing(path, false)
}

fn emit_missing(path: &str, brief: bool) -> ! {
    let root = skill_root();
    let script = root.join("scripts/retrieve_symbolic_patterns_registry.py");
    let module = root.join("src/kubrick/corpus/retrieve_symbolic_patterns_registry.py");
    let base = root.join("src/kubrick/corpus/retrieve_symbolic_patterns.py");
    let judge = root.join("src/kubrick/corpus/fit_judge.py");
    let probe = if brief {
        format!("import traceback\nfrom pathlib import Path\ntry:\n    Path({path:?}).open('r', encoding='utf-8')\nexcept Exception:\n    print(traceback.format_exc(), end='')\n")
    } else {
        format!("import traceback\nfrom pathlib import Path\ntry:\n    Path({path:?}).read_text(encoding='utf-8')\nexcept Exception:\n    print(traceback.format_exc(), end='')\n")
    };
    let pathlib = std::process::Command::new("python3").args(["-c", &probe]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let body = pathlib.lines().skip_while(|line| !line.contains("pathlib.py")).collect::<Vec<_>>().join("\n");
    if brief {
        eprint!(
            "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    runpy.run_module(\"kubrick.corpus.retrieve_symbolic_patterns_registry\", run_name=\"__main__\")\n  File \"<frozen runpy>\", line 229, in run_module\n  File \"<frozen runpy>\", line 88, in _run_code\n  File \"{}\", line 222, in <module>\n    main()\n  File \"{}\", line 182, in main\n    brief = base.read_brief(a.brief)\n            ^^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line 315, in read_brief\n    return _load(Path(path)) if path else yaml.safe_load(sys.stdin.read()) or {{}}\n           ^^^^^^^^^^^^^^^^^\n  File \"{}\", line 108, in _load\n    with path.open(\"r\", encoding=\"utf-8\") as h:\n         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n{}\n",
            script.display(), module.display(), module.display(), base.display(), base.display(), body
        );
    } else {
        eprint!(
            "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    runpy.run_module(\"kubrick.corpus.retrieve_symbolic_patterns_registry\", run_name=\"__main__\")\n  File \"<frozen runpy>\", line 229, in run_module\n  File \"<frozen runpy>\", line 88, in _run_code\n  File \"{}\", line 222, in <module>\n    main()\n  File \"{}\", line 194, in main\n    fit = load_recorded(Path(a.fit_verdicts))\n          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line 53, in load_recorded\n    loaded = yaml_load(path.read_text(encoding=\"utf-8\"))\n                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n{}\n",
            script.display(), module.display(), module.display(), judge.display(), body
        );
    }
    std::process::exit(1);
}

fn dump_receipt(receipt: &Value) -> String {
    let mut text = pyyaml_dump(receipt);
    let Some(inner) = receipt.get("retrieval_receipt") else { return text };
    let Some(gap) = inner.get("pattern_gap_report") else { return text };
    let Some(routes) = gap.get("matched_registry_routes") else { return text };
    if inner.get("matched_registry_routes") != Some(routes) { return text; }
    let block = pyyaml_dump(&Value::Map(vec![("matched_registry_routes".into(), routes.clone())]));
    let nested = block.lines().map(|line| format!("    {line}")).collect::<Vec<_>>().join("\n");
    let anchored = nested.replacen("matched_registry_routes:", "matched_registry_routes: &id001", 1);
    if let Some(at) = text.find(&nested) {
        text.replace_range(at..at + nested.len(), &anchored);
    }
    let top = block.lines().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n");
    if let Some(at) = text.rfind(&top) {
        text.replace_range(at..at + top.len(), "  matched_registry_routes: *id001");
    }
    text
}

fn stamp() -> String {
    std::process::Command::new("date").args(["-u", "+%Y%m%d-%H%M%S"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn main() {
    let yaml_ok = std::process::Command::new("python3").args(["-c", "import yaml"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if !yaml_ok {
        eprintln!("pyyaml required. pip install pyyaml");
        std::process::exit(1);
    }
    let argv = args();
    if flag_present(&argv, "-h") || flag_present(&argv, "--help") {
        print!("{}", help_text());
        return;
    }
    let mut brief_path = None;
    let mut no_cache = false;
    let mut gap_only = false;
    let mut show_routes = false;
    let mut fit_path = None;
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--brief" => { i += 1; if i >= argv.len() { usage_error("argument --brief: expected one argument"); } brief_path = Some(argv[i].clone()); }
            "--no-cache" => no_cache = true,
            "--gap-report-only" => gap_only = true,
            "--show-routes" => show_routes = true,
            "--fit-verdicts" => { i += 1; if i >= argv.len() { usage_error("argument --fit-verdicts: expected one argument"); } fit_path = Some(argv[i].clone()); }
            other => usage_error(&format!("unrecognized arguments: {other}")),
        }
        i += 1;
    }
    let brief = if let Some(path) = brief_path {
        load_path(Path::new(&path))
    } else {
        let mut text = String::new();
        let _ = io::stdin().read_to_string(&mut text);
        parse_yaml(&text).unwrap_or(Value::Map(vec![]))
    };
    let ledger = call_base("ledger_snapshot", &Value::Map(vec![("brief".into(), brief.clone())]));
    let (routes, strong) = route_registry();
    let matched = route_matches(&brief, &routes);
    if show_routes {
        print!("{}", pyyaml_dump(&Value::Map(vec![("matched_routes".into(), Value::List(matched.into_iter().map(Value::Str).collect()))])));
        println!();
        return;
    }
    let key = cache_key(&brief, &ledger);
    let fit = fit_path.as_ref().map(|path| load_recorded(Path::new(path)));
    let cache = out_dir(&["retrieval", "cache-registry"]).join(format!("{key}.json"));
    if !no_cache && fit.is_none() && cache.exists() {
        let mut receipt = load_path(&cache);
        if let Value::Map(map) = &mut receipt {
            if let Some((_, Value::Map(inner))) = map.iter_mut().find(|(k, _)| k == "retrieval_receipt") {
                map_set(inner, "cache_hit", Value::Bool(true));
            }
        }
        print!("{}", dump_receipt(&receipt));
        println!();
        let status = receipt.get("retrieval_receipt").and_then(|r| r.get("status")).and_then(|v| v.as_str()).unwrap_or("");
        std::process::exit(if status == "SELECTED" { 0 } else { 4 });
    }
    let patterns = call_base("load_all_patterns", &Value::Map(vec![]));
    let mut ranked: Vec<Value> = patterns.as_list().cloned().unwrap_or_default().iter().map(|pattern| score_with_registry(pattern, &brief, &ledger, &routes, &matched, &strong)).collect();
    ranked.sort_by(|a, b| {
        let sa = as_score(a.get("total_score"));
        let sb = as_score(b.get("total_score"));
        sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal).then_with(|| py_str(a.get("pattern_id").unwrap_or(&Value::Null)).cmp(&py_str(b.get("pattern_id").unwrap_or(&Value::Null))))
    });
    let mut receipt = lexical_receipt(&brief, &ranked, &ledger, &matched, &routes);
    if let Some(fit) = &fit {
        if let Value::Map(map) = &mut receipt {
            if let Some((_, Value::Map(inner))) = map.iter_mut().find(|(k, _)| k == "retrieval_receipt") {
                let hash = brief_sha256(&brief);
                map_set(inner, "request_hash", Value::Str(format!("{}-jevfit", inner.iter().find(|(k, _)| k == "request_hash").map(|(_, v)| py_str(v)).unwrap_or_default())));
                let recording = fit.get(&hash).cloned();
                let mut wrapper = Value::Map(vec![("retrieval_receipt".into(), Value::Map(inner.clone()))]);
                apply_fit(&mut wrapper, &ranked, recording.as_ref());
                if let Some(updated) = wrapper.get("retrieval_receipt") {
                    *inner = updated.as_map().cloned().unwrap_or_else(|| inner.clone());
                }
            }
        }
    }
    if let Value::Map(map) = &mut receipt {
        if let Some((_, Value::Map(inner))) = map.iter_mut().find(|(k, _)| k == "retrieval_receipt") {
            map_set(inner, "cache_hit", Value::Bool(false));
        }
    }
    if gap_only {
        let gap = receipt.get("retrieval_receipt").and_then(|r| r.get("pattern_gap_report")).cloned().unwrap_or(Value::Map(vec![]));
        print!("{}", pyyaml_dump(&gap));
        println!();
        return;
    }
    let payload = format!("{}\n", dumps_receipt(&receipt));
    let stored = receipt.get("retrieval_receipt").and_then(|r| r.get("request_hash")).map(py_str).unwrap_or(key.clone());
    let cache_path = write_artifact(cache.parent().unwrap(), &format!("{stored}.json"), &payload);
    let logged = write_artifact(&out_dir(&["retrieval", "receipts"]), &format!("receipt-registry-{stored}-{}.json", stamp()), &payload);
    if let Value::Map(map) = &mut receipt {
        if let Some((_, Value::Map(inner))) = map.iter_mut().find(|(k, _)| k == "retrieval_receipt") {
            map_set(inner, "cached_to", Value::Str(cache_path.display().to_string()));
            map_set(inner, "logged_to", Value::Str(logged.display().to_string()));
        }
    }
    print!("{}", dump_receipt(&receipt));
    println!();
    let status = receipt.get("retrieval_receipt").and_then(|r| r.get("status")).and_then(|v| v.as_str()).unwrap_or("");
    std::process::exit(if status == "SELECTED" { 0 } else { 4 });
}
