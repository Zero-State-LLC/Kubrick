include!("../common.rs");

fn as_float(v: &Value) -> Value {
    match v {
        Value::Bool(_) => Value::Null,
        Value::Int(n) => Value::Float(*n as f64),
        Value::Float(n) => Value::Float(*n),
        Value::Str(s) => match s.parse::<f64>() {
            Ok(n) => Value::Float(n),
            Err(_) => Value::Null,
        },
        _ => Value::Null,
    }
}

fn as_number(v: &Value) -> Value {
    match v {
        Value::Bool(_) => Value::Null,
        Value::Int(n) => Value::Float(*n as f64),
        Value::Float(n) => Value::Float(*n),
        _ => Value::Null,
    }
}

fn is_blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        other => {
            let s = match other {
                Value::Str(s) => s.clone(),
                Value::Int(n) => n.to_string(),
                Value::Float(n) => format!("{}", n),
                Value::Bool(b) => {
                    if *b { "True".into() } else { "False".into() }
                }
                _ => String::new(),
            };
            let t = s.trim().to_lowercase();
            t.is_empty() || t == "none" || t == "not_computable"
        }
    }
}

fn as_text(v: &Value) -> Value {
    match v {
        Value::Str(s) => Value::Str(s.trim().to_string()),
        _ => Value::Str(String::new()),
    }
}

fn text_items(v: &Value) -> Value {
    match v {
        Value::Str(s) if !s.trim().is_empty() => Value::List(vec![Value::Str(s.trim().to_string())]),
        Value::List(items) => {
            let mut out = Vec::new();
            for item in items {
                let s = match item {
                    Value::Str(s) => s.trim().to_string(),
                    Value::Int(n) => n.to_string(),
                    Value::Float(n) => format!("{}", n),
                    Value::Bool(b) => if *b { "True".into() } else { "False".into() },
                    Value::Null => "None".into(),
                    _ => String::new(),
                };
                if !s.trim().is_empty() {
                    out.push(Value::Str(s.trim().to_string()));
                }
            }
            Value::List(out)
        }
        _ => Value::List(vec![]),
    }
}

fn unique_casefolded(v: &Value) -> Value {
    let mut seen = Vec::<String>::new();
    let mut out = Vec::new();
    if let Value::List(items) = v {
        for item in items {
            let s = item.as_str().unwrap_or("").to_string();
            let key = s.to_lowercase();
            if key.is_empty() || seen.iter().any(|x| x == &key) {
                continue;
            }
            seen.push(key);
            out.push(Value::Str(s));
        }
    }
    Value::List(out)
}

fn main() {
    let args = args();
    if args.len() >= 2 && (args[1] == "-h" || args[1] == "--help") {
        println!("usage: value_coerce.py [-h] [--call NAME] [--json JSON]");
        return;
    }
    // No-args matches the Python shim: load and exit 0.
    if args.len() == 1 {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "null".into());
    let payload = parse_json(&raw).unwrap_or(Value::Null);
    let result = match call.as_str() {
        "as_float" => as_float(payload.get("value").unwrap_or(&payload)),
        "as_number" => as_number(payload.get("value").unwrap_or(&payload)),
        "is_blank" => Value::Bool(is_blank(payload.get("value").unwrap_or(&payload))),
        "as_text" => as_text(payload.get("value").unwrap_or(&payload)),
        "text_items" => text_items(payload.get("value").unwrap_or(&payload)),
        "unique_casefolded" => unique_casefolded(payload.get("value").unwrap_or(&payload)),
        "as_list" => match payload.get("value").unwrap_or(&payload) {
            Value::List(v) => Value::List(v.clone()),
            _ => Value::List(vec![]),
        },
        _ => Value::Null,
    };
    println!("{}", dumps_indent2(&result));
}
