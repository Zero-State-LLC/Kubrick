use crate::json;
use crate::value::{py_float, Value};

pub fn load(text: &str) -> Result<Value, String> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return json::parse(text);
    }
    let lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    let mut idx = 0;
    Ok(parse_block(&lines, &mut idx, 0))
}

fn indent_of(line: &str) -> i32 {
    line.as_bytes().iter().take_while(|b| **b == b' ').count() as i32
}

fn skip_blank(lines: &[String], idx: &mut usize) {
    while *idx < lines.len() {
        let t = lines[*idx].trim();
        if t.is_empty() || t.starts_with('#') {
            *idx += 1;
        } else {
            break;
        }
    }
}

fn parse_block(lines: &[String], idx: &mut usize, min_indent: i32) -> Value {
    skip_blank(lines, idx);
    if *idx >= lines.len() {
        return Value::object();
    }
    let line = &lines[*idx];
    let ind = indent_of(line);
    if ind < min_indent {
        return Value::object();
    }
    let trimmed = line.trim();
    if trimmed.starts_with("- ") || trimmed == "-" {
        return parse_list(lines, idx, ind);
    }
    parse_map(lines, idx, ind)
}

fn parse_map(lines: &[String], idx: &mut usize, map_indent: i32) -> Value {
    let mut obj = Value::object();
    loop {
        skip_blank(lines, idx);
        if *idx >= lines.len() {
            break;
        }
        let line = &lines[*idx];
        let ind = indent_of(line);
        if ind < map_indent || ind > map_indent {
            break;
        }
        let trimmed = strip_comment(line.trim());
        if trimmed.starts_with("- ") {
            break;
        }
        let Some(colon) = find_colon(trimmed) else {
            *idx += 1;
            continue;
        };
        let key = unquote_key(trimmed[..colon].trim());
        let rest = trimmed[colon + 1..].trim();
        *idx += 1;
        let val = if rest.is_empty() {
            skip_blank(lines, idx);
            if *idx < lines.len() {
                let next = &lines[*idx];
                let nind = indent_of(next);
                let ntrim = next.trim();
                if ntrim.starts_with("- ") || ntrim == "-" {
                    parse_list(lines, idx, nind)
                } else if nind > map_indent {
                    parse_block(lines, idx, map_indent + 1)
                } else {
                    Value::Null
                }
            } else {
                Value::Null
            }
        } else if rest == "|" || rest == ">" || rest.starts_with("|") || rest.starts_with(">") {
            parse_folded(lines, idx, map_indent, rest)
        } else {
            parse_flow_or_scalar(rest)
        };
        obj.set(&key, val);
    }
    obj
}

fn parse_list(lines: &[String], idx: &mut usize, list_indent: i32) -> Value {
    let mut arr = Value::array();
    loop {
        skip_blank(lines, idx);
        if *idx >= lines.len() {
            break;
        }
        let line = &lines[*idx];
        let ind = indent_of(line);
        if ind < list_indent {
            break;
        }
        let trimmed = strip_comment(line.trim());
        if !(trimmed.starts_with("- ") || trimmed == "-") {
            break;
        }
        let rest = if trimmed == "-" {
            String::new()
        } else {
            trimmed[2..].trim().to_string()
        };
        *idx += 1;
        if rest.is_empty() {
            skip_blank(lines, idx);
            if *idx < lines.len() && indent_of(&lines[*idx]) > list_indent {
                arr.push(parse_block(lines, idx, list_indent + 1));
            } else {
                arr.push(Value::Null);
            }
        } else if find_colon(&rest).is_some() && !rest.starts_with('"') && !rest.starts_with('\'')
        {
            let mut obj = Value::object();
            let colon = find_colon(&rest).unwrap();
            let key = unquote_key(rest[..colon].trim());
            let after = rest[colon + 1..].trim();
            if after.is_empty() {
                skip_blank(lines, idx);
                if *idx < lines.len() && indent_of(&lines[*idx]) > list_indent {
                    obj.set(&key, parse_block(lines, idx, list_indent + 1));
                } else {
                    obj.set(&key, Value::Null);
                }
            } else {
                obj.set(&key, parse_flow_or_scalar(after));
            }
            skip_blank(lines, idx);
            while *idx < lines.len() && indent_of(&lines[*idx]) > list_indent {
                let more = parse_map(lines, idx, indent_of(&lines[*idx]));
                for k in more.keys() {
                    obj.set(&k, more.get(&k).cloned().unwrap_or(Value::Null));
                }
            }
            arr.push(obj);
        } else {
            arr.push(parse_flow_or_scalar(&rest));
        }
    }
    arr
}

fn parse_folded(lines: &[String], idx: &mut usize, map_indent: i32, marker: &str) -> Value {
    let folded = marker.starts_with('>');
    let mut parts = Vec::new();
    while *idx < lines.len() {
        let line = &lines[*idx];
        if line.trim().is_empty() {
            parts.push(String::new());
            *idx += 1;
            continue;
        }
        if indent_of(line) <= map_indent {
            break;
        }
        parts.push(line.trim_start().to_string());
        *idx += 1;
    }
    let text = if folded {
        parts.join(" ")
    } else {
        parts.join("\n")
    };
    Value::Str(text)
}

fn find_colon(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut quote = 0u8;
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = c;
            i += 1;
            continue;
        }
        if c == b':' && (i + 1 == b.len() || b[i + 1] == b' ') {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn unquote_key(s: &str) -> String {
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn parse_flow_or_scalar(s: &str) -> Value {
    let t = s.trim();
    if t.starts_with('[') && t.ends_with(']') {
        return parse_flow_seq(t);
    }
    if t.starts_with('{') && t.ends_with('}') {
        return parse_flow_map(t);
    }
    parse_scalar(t)
}

fn parse_flow_map(s: &str) -> Value {
    let inner = s[1..s.len() - 1].trim();
    let mut obj = Value::object();
    if inner.is_empty() {
        return obj;
    }
    for part in split_flow(inner) {
        if let Some((k, v)) = part.split_once(':') {
            obj.set(k.trim().trim_matches('"').trim_matches('\''), parse_flow_or_scalar(v.trim()));
        }
    }
    obj
}

fn parse_flow_seq(s: &str) -> Value {
    let inner = s[1..s.len() - 1].trim();
    let mut arr = Value::array();
    if inner.is_empty() {
        return arr;
    }
    for part in split_flow(inner) {
        arr.push(parse_flow_or_scalar(part.trim()));
    }
    arr
}

fn split_flow(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut quote = '\0';
    let mut depth = 0;
    for ch in s.chars() {
        if quote != '\0' {
            cur.push(ch);
            if ch == quote {
                quote = '\0';
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = ch;
            cur.push(ch);
            continue;
        }
        if ch == '[' || ch == '{' {
            depth += 1;
            cur.push(ch);
            continue;
        }
        if ch == ']' || ch == '}' {
            depth -= 1;
            cur.push(ch);
            continue;
        }
        if ch == ',' && depth == 0 {
            parts.push(cur.trim().to_string());
            cur.clear();
            continue;
        }
        cur.push(ch);
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    parts
}

fn flow_to_json(s: &str) -> String {
    // YAML flow uses single quotes; convert roughly to JSON.
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\'' {
            out.push('"');
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                if chars[i] == '"' {
                    out.push('\\');
                }
                out.push(chars[i]);
                i += 1;
            }
            out.push('"');
            if i < chars.len() {
                i += 1;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn parse_scalar(s: &str) -> Value {
    if s == "null" || s == "~" || s == "Null" || s == "NULL" {
        return Value::Null;
    }
    if s == "true" || s == "True" || s == "TRUE" || s == "yes" || s == "Yes" || s == "on" {
        return Value::Bool(true);
    }
    if s == "false" || s == "False" || s == "FALSE" || s == "no" || s == "No" || s == "off" {
        return Value::Bool(false);
    }
    if s == "{}" {
        return Value::object();
    }
    if s == "[]" {
        return Value::array();
    }
    if s.starts_with('"') {
        if let Some(end) = s[1..].find('"') {
            return Value::Str(unescape_double(&s[1..1 + end]));
        }
    }
    if s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2 {
        return Value::Str(s[1..s.len() - 1].replace("''", "'"));
    }
    if looks_int(s) {
        if let Ok(n) = s.parse::<i64>() {
            return Value::Int(n);
        }
    }
    if looks_float(s) {
        if let Ok(n) = s.parse::<f64>() {
            return Value::Float(n);
        }
    }
    Value::Str(s.to_string())
}

fn looks_int(s: &str) -> bool {
    let t = s.strip_prefix('-').or_else(|| s.strip_prefix('+')).unwrap_or(s);
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit())
}

fn looks_float(s: &str) -> bool {
    s.parse::<f64>().is_ok() && (s.contains('.') || s.contains('e') || s.contains('E'))
}

fn strip_comment(s: &str) -> &str {
    let b = s.as_bytes();
    let mut quote = 0u8;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = c;
            i += 1;
            continue;
        }
        if c == b'#' && (i == 0 || b[i - 1] == b' ') {
            return s[..i].trim_end();
        }
        i += 1;
    }
    s
}

fn unescape_double(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn dump(v: &Value) -> String {
    let mut out = String::new();
    dump_at(v, 0, &mut out, true);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn dump_at(v: &Value, indent: usize, out: &mut String, top: bool) {
    match v {
        Value::Object(items) => {
            if items.is_empty() {
                if top {
                    out.push_str("{}\n");
                } else {
                    out.push_str(" {}");
                }
                return;
            }
            for (k, val) in items {
                out.push_str(&" ".repeat(indent));
                out.push_str(&dump_key(k));
                out.push(':');
                match val {
                    Value::Object(ch) if ch.is_empty() => out.push_str(" {}\n"),
                    Value::Array(ch) if ch.is_empty() => out.push_str(" []\n"),
                    Value::Object(_) => {
                        out.push('\n');
                        dump_at(val, indent + 2, out, false);
                    }
                    Value::Array(_) => {
                        out.push('\n');
                        dump_at(val, indent, out, false);
                    }
                    Value::Str(s) => {
                        out.push(' ');
                        write_wrapped(out, indent + k.len() + 2, &dump_str(s), indent + 2);
                    }
                    other => {
                        out.push(' ');
                        out.push_str(&dump_plain(other));
                        out.push('\n');
                    }
                }
            }
        }
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                if top {
                    out.push('\n');
                }
                return;
            }
            for item in items {
                out.push_str(&" ".repeat(indent));
                out.push_str("- ");
                match item {
                    Value::Object(ch) if ch.is_empty() => out.push_str("{}\n"),
                    Value::Array(_) => {
                        out.push('\n');
                        dump_at(item, indent + 2, out, false);
                    }
                    Value::Object(_) => {
                        // first key on same line
                        let keys = item.keys();
                        if keys.is_empty() {
                            out.push_str("{}\n");
                            continue;
                        }
                        let first = &keys[0];
                        out.push_str(&dump_key(first));
                        out.push(':');
                        let fv = item.get(first).cloned().unwrap_or(Value::Null);
                        match &fv {
                            Value::Object(ch) if ch.is_empty() => out.push_str(" {}\n"),
                            Value::Array(ch) if ch.is_empty() => out.push_str(" []\n"),
                            Value::Object(_) => {
                                out.push('\n');
                                dump_at(&fv, indent + 4, out, false);
                            }
                            Value::Array(_) => {
                                out.push('\n');
                                dump_at(&fv, indent + 2, out, false);
                            }
                            Value::Str(s) => {
                                out.push(' ');
                                out.push_str(&dump_str(s));
                                out.push('\n');
                            }
                            other => {
                                out.push(' ');
                                out.push_str(&dump_plain(other));
                                out.push('\n');
                            }
                        }
                        for k in keys.iter().skip(1) {
                            out.push_str(&" ".repeat(indent + 2));
                            out.push_str(&dump_key(k));
                            out.push(':');
                            let vv = item.get(k).cloned().unwrap_or(Value::Null);
                            match &vv {
                                Value::Object(ch) if ch.is_empty() => out.push_str(" {}\n"),
                                Value::Array(ch) if ch.is_empty() => out.push_str(" []\n"),
                                Value::Object(_) => {
                                    out.push('\n');
                                    dump_at(&vv, indent + 4, out, false);
                                }
                                Value::Array(_) => {
                                    out.push('\n');
                                    dump_at(&vv, indent + 2, out, false);
                                }
                                Value::Str(s) => {
                                    out.push(' ');
                                    write_wrapped(
                                        out,
                                        indent + 2 + k.len() + 2,
                                        &dump_str(s),
                                        indent + 4,
                                    );
                                }
                                other => {
                                    out.push(' ');
                                    out.push_str(&dump_plain(other));
                                    out.push('\n');
                                }
                            }
                        }
                    }
                    Value::Str(s) => {
                        out.push_str(&dump_str(s));
                        out.push('\n');
                    }
                    other => {
                        out.push_str(&dump_plain(other));
                        out.push('\n');
                    }
                }
            }
        }
        other => {
            out.push_str(&dump_plain(other));
            out.push('\n');
        }
    }
}

fn write_wrapped(out: &mut String, prefix_len: usize, scalar: &str, cont_indent: usize) {
    if prefix_len + scalar.chars().count() <= 88 || scalar.starts_with('\'') {
        out.push_str(scalar);
        out.push('\n');
        return;
    }
    // wrap long unquoted/plain? PyYAML wraps long scalars. Keep simple: dump as-is if quoted.
    let mut remaining = scalar;
    let mut first = true;
    while !remaining.is_empty() {
        let width = if first { 80usize.saturating_sub(prefix_len) } else { 80usize.saturating_sub(cont_indent) };
        if remaining.len() <= width || width < 8 {
            if !first {
                out.push_str(&" ".repeat(cont_indent));
            }
            out.push_str(remaining);
            out.push('\n');
            break;
        }
        let mut cut = width.min(remaining.len());
        if let Some(pos) = remaining[..cut].rfind(' ') {
            if pos > 0 {
                cut = pos;
            }
        }
        if !first {
            out.push_str(&" ".repeat(cont_indent));
        }
        out.push_str(remaining[..cut].trim_end());
        out.push('\n');
        remaining = remaining[cut..].trim_start();
        first = false;
    }
}

fn dump_key(k: &str) -> String {
    if needs_quote(k) {
        format!("'{}'", k.replace('\'', "''"))
    } else {
        k.to_string()
    }
}

fn dump_plain(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => py_float(*n),
        Value::Str(s) => dump_str(s),
        _ => String::new(),
    }
}

fn dump_str(s: &str) -> String {
    if s.chars().any(|c| (c as u32) > 0x7e) {
        let mut out = String::from("\"");
        for ch in s.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                c if (c as u32) > 0x7e => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
        return out;
    }
    if needs_quote(s) {
        if s.contains('\n') {
            format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
        } else {
            format!("'{}'", s.replace('\'', "''"))
        }
    } else {
        s.to_string()
    }
}

fn needs_quote(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off"
    ) {
        return true;
    }
    let b = s.as_bytes();
    if b[0] == b' ' || b[s.len() - 1] == b' ' {
        return true;
    }
    if s.contains('\n') {
        return true;
    }
    let bytes = s.as_bytes();
    if matches!(bytes[0], b'{' | b'}' | b'[' | b']' | b',' | b'&' | b'*' | b'!' | b'|' | b'>' | b'<' | b'=' | b'%' | b'@' | b'`' | b'#' | b':' ) {
        return true;
    }
    if s.contains(": ") || s.ends_with(':') || s.contains(" #") {
        return true;
    }
    if s.len() >= 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' && s.contains(':') {
        return true;
    }
    let sc = parse_scalar(s);
    matches!(sc, Value::Int(_) | Value::Float(_))
}
