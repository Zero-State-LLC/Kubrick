fn pyyaml_plain_ok(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if matches!(lower.as_str(), "null" | "~" | "true" | "false" | "yes" | "no" | "on" | "off" | "y" | "n") {
        return false;
    }
    if s.parse::<f64>().is_ok() {
        return false;
    }
    let first = s.chars().next().unwrap();
    if matches!(first, '!' | '&' | '*' | '?' | '|' | '>' | '\'' | '"' | '%' | '@' | '`' | ',' | '[' | ']' | '{' | '}' | '#') {
        return false;
    }
    if s.starts_with("- ") || s.starts_with(": ") || s.starts_with(' ') || s.ends_with(' ') {
        return false;
    }
    if s.contains(": ") || s.ends_with(':') || s.contains(" #") || s.contains('\n') {
        return false;
    }
    true
}

fn pyyaml_scalar(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => {
            if pyyaml_plain_ok(s) {
                s.clone()
            } else {
                format!("'{}'", s.replace('\'', "''"))
            }
        }
        _ => String::new(),
    }
}

fn pyyaml_fold(text: &str, column: usize, indent: usize) -> String {
    let mut out = String::new();
    let mut col = column;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ' ' {
            let mut j = i;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            if j == i + 1 && col > 80 && j < chars.len() {
                out.push('\n');
                out.push_str(&" ".repeat(indent));
                col = indent;
            } else {
                for _ in i..j {
                    out.push(' ');
                    col += 1;
                }
            }
            i = j;
            continue;
        }
        out.push(chars[i]);
        col += 1;
        i += 1;
    }
    out
}

fn write_structured_py(path: &str, data: &Value) -> Result<(), String> {
    let resolved = resolve_bounded_path(path, true, None, true, None)?;
    if let Some(parent) = resolved.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = if resolved.extension().and_then(|s| s.to_str()).unwrap_or("").eq_ignore_ascii_case("json") {
        format!("{}\n", dumps_indent2(data))
    } else {
        pyyaml_dump(data)
    };
    fs::write(&resolved, text).map_err(|e| e.to_string())?;
    Ok(())
}

fn pyyaml_dump(v: &Value) -> String {
    let mut out = String::new();
    pyyaml_write(v, 0, &mut out, true);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn pyyaml_write(v: &Value, indent: usize, out: &mut String, top: bool) {
    match v {
        Value::Map(items) => {
            if items.is_empty() {
                out.push_str("{}");
                if top { out.push('\n'); }
                return;
            }
            for (k, val) in items {
                out.push_str(&" ".repeat(indent));
                let key = if pyyaml_plain_ok(k) { k.clone() } else { format!("'{}'", k.replace('\'', "''")) };
                out.push_str(&key);
                out.push(':');
                match val {
                    Value::Map(m) if m.is_empty() => out.push_str(" {}\n"),
                    Value::List(l) if l.is_empty() => out.push_str(" []\n"),
                    Value::List(_) => {
                        out.push('\n');
                        pyyaml_write(val, indent, out, false);
                    }
                    Value::Map(_) => {
                        out.push('\n');
                        pyyaml_write(val, indent + 2, out, false);
                    }
                    other => {
                        out.push(' ');
                        let scalar = pyyaml_scalar(other);
                        let column = indent + key.len() + 2;
                        out.push_str(&pyyaml_fold(&scalar, column, indent + 2));
                        out.push('\n');
                    }
                }
            }
        }
        Value::List(items) => {
            if items.is_empty() {
                out.push_str("[]");
                if top { out.push('\n'); }
                return;
            }
            for item in items {
                out.push_str(&" ".repeat(indent));
                out.push('-');
                match item {
                    Value::Map(m) if m.is_empty() => out.push_str(" {}\n"),
                    Value::List(l) if l.is_empty() => out.push_str(" []\n"),
                    Value::Map(entries) => {
                        for (n, (k, val)) in entries.iter().enumerate() {
                            if n == 0 {
                                out.push(' ');
                            } else {
                                out.push_str(&" ".repeat(indent + 2));
                            }
                            let key = if pyyaml_plain_ok(k) { k.clone() } else { format!("'{}'", k.replace('\'', "''")) };
                            out.push_str(&key);
                            out.push(':');
                            match val {
                                Value::Map(m) if m.is_empty() => out.push_str(" {}\n"),
                                Value::List(l) if l.is_empty() => out.push_str(" []\n"),
                                Value::List(_) => {
                                    out.push('\n');
                                    pyyaml_write(val, indent + 2, out, false);
                                }
                                Value::Map(_) => {
                                    out.push('\n');
                                    pyyaml_write(val, indent + 4, out, false);
                                }
                                other => {
                                    out.push(' ');
                                    let scalar = pyyaml_scalar(other);
                                    let column = indent + 2 + key.len() + 2;
                                    out.push_str(&pyyaml_fold(&scalar, column, indent + 4));
                                    out.push('\n');
                                }
                            }
                        }
                    }
                    Value::List(_) => {
                        out.push('\n');
                        pyyaml_write(item, indent + 2, out, false);
                    }
                    other => {
                        out.push(' ');
                        let scalar = pyyaml_scalar(other);
                        out.push_str(&pyyaml_fold(&scalar, indent + 2, indent + 2));
                        out.push('\n');
                    }
                }
            }
        }
        other => {
            out.push_str(&pyyaml_scalar(other));
            out.push('\n');
        }
    }
}
