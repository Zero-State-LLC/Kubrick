include!("../common.rs");

fn whole_seconds(v: &Value) -> Option<i64> {
    let n = match v {
        Value::Bool(_) => return None,
        Value::Int(n) => *n as f64,
        Value::Float(n) => *n,
        _ => return None,
    };
    if n <= 0.0 || n != (n as i64) as f64 {
        return None;
    }
    Some(n as i64)
}

fn estimate_available(row: &Value) -> bool {
    if row.get("estimate_available").is_some() {
        return !matches!(row.get("estimate_available"), Some(Value::Bool(false)));
    }
    if row.get("estimateAvailable").is_some() {
        return !matches!(row.get("estimateAvailable"), Some(Value::Bool(false)));
    }
    true
}

fn quote_unavailable(seconds: &Value) -> Value {
    let whole = whole_seconds(seconds);
    let credits = match whole {
        Some(4) => Some(62),
        Some(5) => Some(77),
        Some(6) => Some(93),
        _ => None,
    };
    if whole.is_none() || credits.is_none() {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("credits".into(), Value::Null),
            ("generated_seconds".into(), whole.map(Value::Int).unwrap_or(Value::Null)),
            ("source".into(), Value::Str("billed_rate_table".into())),
            ("message".into(), Value::Str("estimateAvailable is false and this duration has no billed rate".into())),
        ]);
    }
    Value::Map(vec![
        ("status".into(), Value::Str("INFERRED".into())),
        ("credits".into(), Value::Int(credits.unwrap())),
        ("generated_seconds".into(), Value::Int(whole.unwrap())),
        ("source".into(), Value::Str("billed_rate_table".into())),
        ("estimate_available".into(), Value::Bool(false)),
    ])
}

fn classify_submit(payload: &Value) -> Value {
    let code = provider_code(payload);
    let key = object_key(payload);
    if code == Some(-32001) {
        return Value::Map(vec![
            ("kind".into(), Value::Str("reconcile_later".into())),
            ("code".into(), Value::Int(-32001)),
            ("retry_submit".into(), Value::Bool(false)),
            ("second_submit".into(), Value::Bool(false)),
            ("poll_object_key".into(), key.map(Value::Str).unwrap_or(Value::Null)),
            ("poll_seconds".into(), Value::Int(360)),
            ("nodes_per_call".into(), Value::Int(1)),
        ]);
    }
    Value::Map(vec![
        ("kind".into(), Value::Str("submit_result".into())),
        ("code".into(), code.map(Value::Int).unwrap_or(Value::Null)),
        ("retry_submit".into(), Value::Bool(false)),
        ("second_submit".into(), Value::Bool(false)),
        ("poll_object_key".into(), key.map(Value::Str).unwrap_or(Value::Null)),
        ("nodes_per_call".into(), Value::Int(1)),
    ])
}

fn provider_code(payload: &Value) -> Option<i64> {
    for key in ["code", "error_code"] {
        if let Some(Value::Int(n)) = payload.get(key) {
            return Some(*n);
        }
    }
    if let Some(err) = payload.get("error") {
        if let Some(Value::Int(n)) = err.get("code") {
            return Some(*n);
        }
    }
    None
}

fn object_key(payload: &Value) -> Option<String> {
    for key in ["objectKey", "object_key"] {
        if let Some(Value::Str(s)) = payload.get(key) {
            if !s.trim().is_empty() {
                return Some(s.trim().to_string());
            }
        }
    }
    None
}

fn closed_estimate(message: &str) -> Value {
    Value::Map(vec![
        ("label".into(), Value::Str("INFERRED".into())),
        ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
        ("unit".into(), Value::Null),
        ("resolution".into(), Value::Null),
        ("rate".into(), Value::Null),
        ("shots".into(), Value::List(vec![])),
        ("total_credits".into(), Value::Null),
        ("message".into(), Value::Str(message.into())),
        ("unavailable_quote".into(), Value::Str("billed_rate_table".into())),
    ])
}

fn apply_unavailable_quotes(estimate: &Value, paid: &[Value]) -> Value {
    let Some(Value::List(shots)) = estimate.get("shots") else {
        return closed_estimate("spend estimate has no shot list");
    };
    let mut revised = Vec::new();
    let mut total = 0.0;
    let mut used = false;
    for item in shots {
        if item.as_map().is_none() {
            return closed_estimate("spend estimate shot is not an object");
        }
        let mut current = item.as_map().cloned().unwrap_or_default();
        let name = item.get_str("shot").trim().to_string();
        let matched = paid.iter().find(|row| row.get_str("shot").trim() == name);
        if let Some(row) = matched {
            if !estimate_available(row) {
                let quoted = quote_unavailable(row.get("generated_seconds").unwrap_or(&Value::Null));
                if quoted.get_str("status") != "INFERRED" {
                    let text = quoted.get_str("message");
                    return closed_estimate(if text.is_empty() { "billed rate is not computable" } else { &text });
                }
                map_set(&mut current, "credits", quoted.get("credits").cloned().unwrap_or(Value::Null));
                map_set(&mut current, "quote", Value::Str("billed_rate_table".into()));
                used = true;
            }
        }
        let amount = match current.iter().find(|(k, _)| k == "credits").map(|(_, v)| v) {
            Some(Value::Int(n)) => Some(*n as f64),
            Some(Value::Float(n)) => Some(*n),
            _ => None,
        };
        let Some(amount) = amount else {
            return closed_estimate("spend estimate credits are missing");
        };
        total += amount;
        revised.push(Value::Map(current));
    }
    if !used {
        return estimate.clone();
    }
    let mut result = estimate.as_map().cloned().unwrap_or_default();
    map_set(&mut result, "shots", Value::List(revised));
    let total_v = if total == (total as i64) as f64 { Value::Int(total as i64) } else { Value::Float(total) };
    map_set(&mut result, "total_credits", total_v);
    map_set(&mut result, "unavailable_quote", Value::Str("billed_rate_table".into()));
    Value::Map(result)
}

fn reconcile_late_bill(entries: &[Value], bill: &Value) -> Value {
    let mut kept: Vec<Value> = entries.iter().map(|item| item.clone()).collect();
    let key = object_key(bill);
    let credits = match bill.get("credits") {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    };
    if key.is_none() {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("reason".into(), Value::Str("late bill has no object key".into())),
            ("entries".into(), Value::List(kept)),
            ("appended_submit".into(), Value::Bool(false)),
        ]);
    }
    if credits.is_none() {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("reason".into(), Value::Str("late bill credits are missing".into())),
            ("entries".into(), Value::List(kept)),
            ("appended_submit".into(), Value::Bool(false)),
        ]);
    }
    let key = key.unwrap();
    let credits = credits.unwrap();
    let mut matched = false;
    let mut updated = Vec::new();
    for row in kept.drain(..) {
        let mut row_map = row.as_map().cloned().unwrap_or_default();
        let same = row.get_str("kind") == "reconcile_later"
            && row.get_str("poll_object_key") == key
            && !matches!(row.get("reconciled"), Some(Value::Bool(true)));
        if !matched && same {
            map_set(&mut row_map, "reconciled", Value::Bool(true));
            let credit_v = if credits == (credits as i64) as f64 { Value::Float(credits) } else { Value::Float(credits) };
            map_set(&mut row_map, "billed_credits", credit_v);
            matched = true;
        }
        updated.push(Value::Map(row_map));
    }
    if !matched {
        return Value::Map(vec![
            ("status".into(), Value::Str("NOT_COMPUTABLE".into())),
            ("reason".into(), Value::Str("no reconcile-later row for this object key".into())),
            ("entries".into(), Value::List(updated)),
            ("appended_submit".into(), Value::Bool(false)),
        ]);
    }
    updated.push(Value::Map(vec![
        ("kind".into(), Value::Str("late_bill".into())),
        ("object_key".into(), Value::Str(key)),
        ("credits".into(), Value::Float(credits)),
        ("submit".into(), Value::Bool(false)),
    ]));
    Value::Map(vec![
        ("status".into(), Value::Str("PROPOSED".into())),
        ("entries".into(), Value::List(updated)),
        ("appended_submit".into(), Value::Bool(false)),
    ])
}

fn main() {
    let args = args();
    if args.len() == 1 { return; }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "null".into());
    let payload = parse_json(&raw).unwrap_or(Value::Null);
    match call.as_str() {
        "whole_seconds" => match whole_seconds(&payload) {
            Some(n) => println!("{n}"),
            None => println!("null"),
        },
        "estimate_available" => println!("{}", if estimate_available(&payload) { "true" } else { "false" }),
        "quote_unavailable" => println!("{}", dumps_indent2(&quote_unavailable(&payload))),
        "classify_submit" => println!("{}", dumps_indent2(&classify_submit(&payload))),
        "reconcile_late_bill" => {
            let entries = payload.get("entries").and_then(|v| v.as_list()).cloned().unwrap_or_default();
            let bill = payload.get("bill").cloned().unwrap_or(Value::Map(vec![]));
            println!("{}", dumps_indent2(&reconcile_late_bill(&entries, &bill)));
        }
        "apply_unavailable_quotes" => {
            let estimate = payload.get("estimate").cloned().unwrap_or(Value::Map(vec![]));
            let paid = payload.get("paid").and_then(|v| v.as_list()).cloned().unwrap_or_default();
            println!("{}", dumps_indent2(&apply_unavailable_quotes(&estimate, &paid)));
        }
        _ => {}
    }
}
