include!("../common.rs");

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::Str(s) => vec![s.clone()],
        Value::List(items) => {
            let mut out = Vec::new();
            for item in items {
                out.extend(strings(item));
            }
            out
        }
        _ => vec![],
    }
}

fn normalize_phrase(text: &str) -> String {
    text.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn leakage_findings(layers: &Value) -> Vec<String> {
    let keys = ["layout_geometry", "semantics_function", "attributes_states"];
    let mut owners: Vec<(String, Vec<String>)> = Vec::new();
    for key in keys {
        let mut seen = Vec::<String>::new();
        let empty = Value::List(vec![]);
        let raws = strings(layers.get(key).unwrap_or(&empty));
        for raw in raws {
            let phrase = normalize_phrase(&raw);
            if phrase.split(' ').count() < 2 || seen.iter().any(|s| s == &phrase) {
                continue;
            }
            seen.push(phrase.clone());
            if let Some(slot) = owners.iter_mut().find(|(p, _)| p == &phrase) {
                slot.1.push(key.to_string());
            } else {
                owners.push((phrase, vec![key.to_string()]));
            }
        }
    }
    owners.sort_by(|a, b| a.0.cmp(&b.0));
    let mut findings = Vec::new();
    for (phrase, layers_used) in owners {
        if layers_used.len() < 2 {
            continue;
        }
        for i in 0..layers_used.len() {
            for j in i + 1..layers_used.len() {
                findings.push(format!(
                    "attribute leakage detected across disentangled layers: phrase '{}' is repeated in {} and {}",
                    phrase, layers_used[i], layers_used[j]
                ));
            }
        }
    }
    findings
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    if args.len() >= 2 && (args[1] == "-h" || args[1] == "--help") {
        println!("usage: layer_leakage.py [--json JSON]");
        return;
    }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let layers = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let findings = leakage_findings(&layers);
    let list = Value::List(findings.into_iter().map(Value::Str).collect());
    println!("{}", dumps_indent2(&list));
}
