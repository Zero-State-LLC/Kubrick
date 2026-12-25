use serde_json::Value;

pub fn python_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => python_repr_str(s),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(python_repr).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Object(map) => {
            let inner: Vec<String> = map
                .iter()
                .map(|(k, val)| format!("{}: {}", python_repr_str(k), python_repr(val)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

pub fn python_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

pub fn python_json_dumps(v: &Value, indent: Option<usize>, sort_keys: bool, ensure_ascii: bool) -> String {
    python_json_dumps_ex(v, indent, sort_keys, ensure_ascii, false)
}

pub fn python_json_dumps_canonical(v: &Value) -> String {
    python_json_dumps_ex(v, None, true, true, true)
}

pub fn python_json_dumps_ex(
    v: &Value,
    indent: Option<usize>,
    sort_keys: bool,
    ensure_ascii: bool,
    compact: bool,
) -> String {
    let mut out = String::new();
    dump_json(v, indent, sort_keys, ensure_ascii, compact, 0, &mut out);
    out
}

fn dump_json(
    v: &Value,
    indent: Option<usize>,
    sort_keys: bool,
    ensure_ascii: bool,
    compact: bool,
    level: usize,
    out: &mut String,
) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(&python_json_number(n)),
        Value::String(s) => out.push_str(&json_escape(s, ensure_ascii)),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            if let Some(ind) = indent {
                out.push('\n');
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&" ".repeat(ind * (level + 1)));
                    dump_json(item, indent, sort_keys, ensure_ascii, compact, level + 1, out);
                    if i + 1 != items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&" ".repeat(ind * level));
            } else {
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(if compact { "," } else { ", " });
                    }
                    dump_json(item, indent, sort_keys, ensure_ascii, compact, level + 1, out);
                }
            }
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut keys: Vec<&String> = map.keys().collect();
            if sort_keys {
                keys.sort();
            }
            out.push('{');
            if let Some(ind) = indent {
                out.push('\n');
                for (i, key) in keys.iter().enumerate() {
                    out.push_str(&" ".repeat(ind * (level + 1)));
                    out.push_str(&json_escape(key, ensure_ascii));
                    out.push_str(": ");
                    dump_json(&map[*key], indent, sort_keys, ensure_ascii, compact, level + 1, out);
                    if i + 1 != keys.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&" ".repeat(ind * level));
            } else {
                for (i, key) in keys.iter().enumerate() {
                    if i > 0 {
                        out.push_str(if compact { "," } else { ", " });
                    }
                    out.push_str(&json_escape(key, ensure_ascii));
                    out.push_str(if compact { ":" } else { ": " });
                    dump_json(&map[*key], indent, sort_keys, ensure_ascii, compact, level + 1, out);
                }
            }
            out.push('}');
        }
    }
}

fn python_json_number(n: &serde_json::Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    if let Some(u) = n.as_u64() {
        return u.to_string();
    }
    if let Some(f) = n.as_f64() {
        if f.is_nan() {
            return "NaN".into();
        }
        if f.is_infinite() {
            return if f.is_sign_positive() { "Infinity".into() } else { "-Infinity".into() };
        }
        let s = format!("{}", f);
        if !s.contains('.') && !s.contains('e') && !s.contains('E') {
            return format!("{}.0", s);
        }
        return s;
    }
    n.to_string()
}

fn json_escape(s: &str, ensure_ascii: bool) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ensure_ascii && (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data);
    format!("{:x}", hasher.finalize())
}

pub fn python_round(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    let scaled = value * factor;
    let rounded = scaled.round();
    // Python 3 round uses bankers rounding for exact .5
    let frac = (scaled - scaled.trunc()).abs();
    let result = if (frac - 0.5).abs() < 1e-12 {
        let trunc = scaled.trunc();
        if (trunc as i64) % 2 == 0 {
            trunc
        } else {
            trunc + scaled.signum()
        }
    } else {
        rounded
    };
    result / factor
}
