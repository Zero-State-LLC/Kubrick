include!("../common.rs");

fn blank(s: &str) -> bool {
    let t = s.trim().to_lowercase();
    t.is_empty() || t == "none" || t == "not_computable"
}

fn string_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Str(s)) => if blank(s) { vec![] } else { vec![s.trim().to_string()] },
        Some(Value::List(items)) => items.iter().filter_map(|item| {
            let s = match item { Value::Str(s) => s.clone(), _ => String::new() };
            if blank(&s) { None } else { Some(s.trim().to_string()) }
        }).collect(),
        _ => vec![],
    }
}

fn strip_lock(text: &str) -> String {
    let t = text.trim();
    let lower = t.to_lowercase();
    for prefix in ["character-lock:", "identity-lock:", "identity:"] {
        if lower.starts_with(prefix) {
            return t[prefix.len()..].trim().to_string();
        }
    }
    t.to_string()
}

fn collect_character_locks(source: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for item in string_list(source.get("character_locks")) {
        found.push(strip_lock(&item));
    }
    for item in string_list(source.get("production_constraints")) {
        let lower = item.trim().to_lowercase();
        if lower.starts_with("character-lock:") || lower.starts_with("identity-lock:") {
            let rest = item.splitn(2, ':').nth(1).unwrap_or("").trim();
            found.push(strip_lock(rest));
        }
    }
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for item in found {
        let key = item.to_lowercase();
        if key.is_empty() || seen.contains(&key) { continue; }
        seen.push(key);
        out.push(item);
    }
    out
}

fn ratio_token(text: &str) -> Option<String> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            let mut digits = 0;
            while i < b.len() && b[i].is_ascii_digit() && digits < 2 { i += 1; digits += 1; }
            if i < b.len() && b[i] == b':' {
                i += 1;
                let mut d2 = 0;
                let mid = i;
                while i < b.len() && b[i].is_ascii_digit() && d2 < 2 { i += 1; d2 += 1; }
                if d2 > 0 {
                    let before_ok = start == 0 || !b[start-1].is_ascii_digit();
                    let after_ok = i == b.len() || !b[i].is_ascii_digit();
                    if before_ok && after_ok {
                        return Some(text[start..i].to_string());
                    }
                }
                i = mid;
            }
        } else {
            i += 1;
        }
    }
    None
}

fn aspect_ratio_from(source: &Value) -> Value {
    for key in ["aspectRatio", "aspect_ratio"] {
        if let Some(Value::Str(s)) = source.get(key) {
            if let Some(tok) = ratio_token(s) {
                return Value::Str(tok);
            }
        }
    }
    for item in string_list(source.get("production_constraints")) {
        if let Some(tok) = ratio_token(&item) {
            return Value::Str(tok);
        }
    }
    Value::Null
}

fn main() {
    let args = args();
    if args.len() == 1 || flag_present(&args, "--help") || flag_present(&args, "-h") { return; }
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let source = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    let call = flag_value(&args, "--call").unwrap_or_else(|| "collect_character_locks".into());
    let result = if call == "aspect_ratio_from" {
        aspect_ratio_from(&source)
    } else {
        Value::List(collect_character_locks(&source).into_iter().map(Value::Str).collect())
    };
    println!("{}", dumps_indent2(&result));
}
