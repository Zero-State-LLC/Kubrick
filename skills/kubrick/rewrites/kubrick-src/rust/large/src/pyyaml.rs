use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

pub fn safe_dump(v: &Value) -> String {
    let mut out = String::new();
    dump_node(v, 0, true, &mut out);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub fn safe_dump_aliases(v: &Value) -> String {
    let mut state = AliasState::default();
    collect_aliases(v, &mut state);
    let mut out = String::new();
    dump_node_aliases(v, 0, true, &mut out, &mut state);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn dump_node_aliases(v: &Value, indent: usize, root: bool, out: &mut String, state: &mut AliasState) {
    match v {
        Value::Object(map) => dump_mapping_aliases(map, indent, root, out, state),
        Value::Array(items) => dump_sequence_aliases(items, indent, out, state),
        _ => {
            write_scalar(v, indent, indent, out);
            out.push('\n');
        }
    }
}

fn dump_mapping_aliases(map: &serde_json::Map<String, Value>, indent: usize, _root: bool, out: &mut String, state: &mut AliasState) {
    if map.is_empty() {
        out.push_str("{}");
        return;
    }
    for (k, val) in map {
        out.push_str(&" ".repeat(indent));
        write_key(k, indent, out);
        out.push(':');
        if let Some(alias) = alias_prefix(val, state, out) {
            if !alias.is_empty() {
                out.push(' ');
                out.push_str(&alias);
                out.push('\n');
                continue;
            }
        }
        match val {
            Value::Object(child) if child.is_empty() => out.push_str(" {}\n"),
            Value::Array(child) if child.is_empty() => out.push_str(" []\n"),
            Value::Object(child) => {
                out.push('\n');
                dump_mapping_aliases(child, indent + 2, false, out, state);
            }
            Value::Array(child) => {
                out.push('\n');
                dump_sequence_aliases(child, indent, out, state);
            }
            _ => {
                out.push(' ');
                write_scalar(val, indent, indent + 2, out);
                out.push('\n');
            }
        }
    }
}

fn dump_sequence_aliases(items: &[Value], indent: usize, out: &mut String, state: &mut AliasState) {
    if items.is_empty() {
        out.push_str("[]");
        return;
    }
    for item in items {
        out.push_str(&" ".repeat(indent));
        out.push('-');
        if let Some(alias) = alias_prefix(item, state, out) {
            if !alias.is_empty() {
                out.push(' ');
                out.push_str(&alias);
            }
            out.push('\n');
            continue;
        }
        match item {
            Value::Object(child) if child.is_empty() => out.push_str(" {}\n"),
            Value::Array(child) if child.is_empty() => out.push_str(" []\n"),
            Value::Object(child) => {
                let mut first = true;
                for (k, val) in child {
                    if first {
                        out.push(' ');
                        first = false;
                    } else {
                        out.push_str(&" ".repeat(indent + 2));
                    }
                    write_key(k, indent + 2, out);
                    out.push(':');
                    if let Some(alias) = alias_prefix(val, state, out) {
                        if !alias.is_empty() {
                            out.push(' ');
                            out.push_str(&alias);
                        }
                        out.push('\n');
                        continue;
                    }
                    match val {
                        Value::Object(n) if n.is_empty() => out.push_str(" {}\n"),
                        Value::Array(n) if n.is_empty() => out.push_str(" []\n"),
                        Value::Object(n) => {
                            out.push('\n');
                            dump_mapping_aliases(n, indent + 4, false, out, state);
                        }
                        Value::Array(n) => {
                            out.push('\n');
                            dump_sequence_aliases(n, indent + 2, out, state);
                        }
                        _ => {
                            out.push(' ');
                            write_scalar(val, indent + 2, indent + 4, out);
                            out.push('\n');
                        }
                    }
                }
            }
            Value::Array(child) => {
                out.push('\n');
                dump_sequence_aliases(child, indent + 2, out, state);
            }
            _ => {
                out.push(' ');
                write_scalar(item, indent, indent + 2, out);
                out.push('\n');
            }
        }
    }
}

#[derive(Default)]
struct AliasState {
    counts: std::collections::HashMap<String, usize>,
    ids: std::collections::HashMap<String, usize>,
    next_id: usize,
    emitted: std::collections::HashSet<String>,
}

fn alias_key(v: &Value) -> Option<String> {
    match v {
        Value::Array(a) if !a.is_empty() => Some(format!("A:{}", v)),
        Value::Object(m) if !m.is_empty() => Some(format!("O:{}", v)),
        _ => None,
    }
}

fn collect_aliases(v: &Value, state: &mut AliasState) {
    if let Some(key) = alias_key(v) {
        *state.counts.entry(key).or_insert(0) += 1;
    }
    match v {
        Value::Array(items) => {
            for item in items { collect_aliases(item, state); }
        }
        Value::Object(map) => {
            for val in map.values() { collect_aliases(val, state); }
        }
        _ => {}
    }
}

fn alias_prefix(v: &Value, state: &mut AliasState, out: &mut String) -> Option<String> {
    let key = alias_key(v)?;
    if state.counts.get(&key).copied().unwrap_or(0) < 2 {
        return None;
    }
    if state.emitted.contains(&key) {
        let id = state.ids[&key];
        return Some(format!("*id{:03}", id));
    }
    state.next_id += 1;
    let id = state.next_id;
    state.ids.insert(key.clone(), id);
    state.emitted.insert(key);
    out.push(' ');
    out.push_str(&format!("&id{:03}", id));
    Some(String::new())
}

fn dump_node(v: &Value, indent: usize, root: bool, out: &mut String) {
    match v {
        Value::Object(map) => dump_mapping(map, indent, root, out),
        Value::Array(items) => dump_sequence(items, indent, out),
        _ => {
            write_scalar(v, indent, indent, out);
            out.push('\n');
        }
    }
}

fn dump_mapping(map: &serde_json::Map<String, Value>, indent: usize, _root: bool, out: &mut String) {
    if map.is_empty() {
        out.push_str("{}");
        return;
    }
    let mut first = true;
    for (k, val) in map {
        if !first {
            // caller handles leading placement
        }
        first = false;
        out.push_str(&" ".repeat(indent));
        write_key(k, indent, out);
        out.push(':');
        match val {
            Value::Object(child) if child.is_empty() => {
                out.push_str(" {}\n");
            }
            Value::Array(child) if child.is_empty() => {
                out.push_str(" []\n");
            }
            Value::Object(child) => {
                out.push('\n');
                dump_mapping(child, indent + 2, false, out);
            }
            Value::Array(child) => {
                out.push('\n');
                dump_sequence(child, indent, out);
            }
            _ => {
                out.push(' ');
                write_scalar(val, indent, indent + 2, out);
                out.push('\n');
            }
        }
    }
}

fn dump_sequence(items: &[Value], indent: usize, out: &mut String) {
    if items.is_empty() {
        out.push_str("[]");
        return;
    }
    for item in items {
        out.push_str(&" ".repeat(indent));
        out.push('-');
        match item {
            Value::Object(child) if child.is_empty() => out.push_str(" {}\n"),
            Value::Array(child) if child.is_empty() => out.push_str(" []\n"),
            Value::Object(child) => {
                let mut first = true;
                for (k, val) in child {
                    if first {
                        out.push(' ');
                        first = false;
                    } else {
                        out.push_str(&" ".repeat(indent + 2));
                    }
                    write_key(k, indent + 2, out);
                    out.push(':');
                    match val {
                        Value::Object(n) if n.is_empty() => out.push_str(" {}\n"),
                        Value::Array(n) if n.is_empty() => out.push_str(" []\n"),
                        Value::Object(n) => {
                            out.push('\n');
                            dump_mapping(n, indent + 4, false, out);
                        }
                        Value::Array(n) => {
                            out.push('\n');
                            dump_sequence(n, indent + 2, out);
                        }
                        _ => {
                            out.push(' ');
                            write_scalar(val, indent + 2, indent + 4, out);
                            out.push('\n');
                        }
                    }
                }
            }
            Value::Array(child) => {
                out.push('\n');
                dump_sequence(child, indent + 2, out);
            }
            _ => {
                out.push(' ');
                write_scalar(item, indent, indent + 2, out);
                out.push('\n');
            }
        }
    }
}

fn write_key(key: &str, indent: usize, out: &mut String) {
    write_text_scalar(key, indent, indent + 2, out, true);
}

fn write_scalar(v: &Value, indent: usize, cont: usize, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(&yaml_number(n)),
        Value::String(s) => write_text_scalar(s, indent, cont, out, false),
        Value::Array(_) => out.push_str("[]"),
        Value::Object(_) => out.push_str("{}"),
    }
}

fn write_text_scalar(s: &str, _indent: usize, cont: usize, out: &mut String, _key: bool) {
    if s.is_empty() {
        out.push_str("''");
        return;
    }
    if implicit_str(s) && allow_block_plain(s) {
        write_wrapped(out, s, cont, false, false);
    } else if allow_single_quoted(s) {
        out.push('\'');
        write_wrapped(out, &s.replace('\'', "''"), cont, true, false);
        out.push('\'');
    } else {
        out.push('"');
        write_double_body(out, s, cont);
        out.push('"');
    }
}

fn write_wrapped(out: &mut String, text: &str, cont: usize, quoted: bool, _double: bool) {
    let chars: Vec<char> = text.chars().collect();
    let mut col = current_col(out);
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == ' ' {
            // PyYAML wraps a single space only after the column has already passed 80.
            let mut j = i;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            if j == i + 1 && col > 80 && i != 0 && j != chars.len() {
                out.push('\n');
                out.push_str(&" ".repeat(cont));
                col = cont;
            } else {
                for _ in i..j {
                    out.push(' ');
                    col += 1;
                }
            }
            i = j;
            continue;
        }
        if chars[i] == '\n' {
            out.push('\n');
            if quoted {
                out.push('\n');
            }
            out.push_str(&" ".repeat(cont));
            col = cont;
            i += 1;
            continue;
        }
        out.push(chars[i]);
        col += 1;
        i += 1;
    }
}

fn write_double_body(out: &mut String, text: &str, cont: usize) {
    let mut col = current_col(out);
    for ch in text.chars() {
        let piece = if needs_double_escape(ch) {
            double_escape(ch)
        } else {
            ch.to_string()
        };
        if col + piece.chars().count() > 80 && ch == ' ' {
            out.push('\\');
            out.push('\n');
            out.push_str(&" ".repeat(cont));
            col = cont;
            if ch == ' ' {
                out.push('\\');
                col += 1;
            }
            continue;
        }
        out.push_str(&piece);
        col += piece.chars().count();
    }
}

fn current_col(out: &str) -> usize {
    out.rsplit('\n').next().unwrap_or("").chars().count()
}

fn yaml_number(n: &serde_json::Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    if let Some(u) = n.as_u64() {
        return u.to_string();
    }
    if let Some(f) = n.as_f64() {
        if f.is_infinite() {
            return if f.is_sign_positive() { ".inf".into() } else { "-.inf".into() };
        }
        if f.is_nan() {
            return ".nan".into();
        }
        let s = format!("{}", f);
        if !s.contains('.') && !s.contains('e') && !s.contains('E') {
            return format!("{}.0", s);
        }
        return s;
    }
    n.to_string()
}

fn implicit_str(s: &str) -> bool {
    resolve_tag(s) == "str"
}

fn resolve_tag(s: &str) -> &'static str {
    if bool_re().is_match(s) {
        return "bool";
    }
    if float_re().is_match(s) {
        return "float";
    }
    if int_re().is_match(s) {
        return "int";
    }
    if s == "<<" {
        return "merge";
    }
    if null_re().is_match(s) {
        return "null";
    }
    if timestamp_re().is_match(s) {
        return "timestamp";
    }
    if s == "=" {
        return "value";
    }
    "str"
}

fn bool_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:yes|Yes|YES|no|No|NO|true|True|TRUE|false|False|FALSE|on|On|ON|off|Off|OFF)$")
            .unwrap()
    })
}
fn float_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:[-+]?(?:[0-9][0-9_]*)\.[0-9_]*(?:[eE][-+][0-9]+)?|\.[0-9][0-9_]*(?:[eE][-+][0-9]+)?|[-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))$").unwrap()
    })
}
fn int_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:[-+]?0b[0-1_]+|[-+]?0[0-7_]+|[-+]?(?:0|[1-9][0-9_]*)|[-+]?0x[0-9a-fA-F_]+|[-+]?[1-9][0-9_]*(?::[0-5]?[0-9])+)$").unwrap()
    })
}
fn null_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?:~|null|Null|NULL)$").unwrap())
}
fn timestamp_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]|[0-9][0-9][0-9][0-9]-[0-9][0-9]?-[0-9][0-9]?(?:[Tt]|[ \t]+)[0-9][0-9]?:[0-9][0-9]:[0-9][0-9](?:\.[0-9]*)?(?:[ \t]*(?:Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)$").unwrap()
    })
}

fn allow_block_plain(s: &str) -> bool {
    analyze(s).0
}
fn allow_single_quoted(s: &str) -> bool {
    analyze(s).1
}

fn analyze(scalar: &str) -> (bool, bool) {
    if scalar.is_empty() {
        return (true, true);
    }
    let chars: Vec<char> = scalar.chars().collect();
    let mut block_indicators = scalar.starts_with("---") || scalar.starts_with("...");
    let mut line_breaks = false;
    let mut special = false;
    let mut leading_space = false;
    let mut leading_break = false;
    let mut trailing_space = false;
    let mut trailing_break = false;
    let mut break_space = false;
    let mut space_break = false;
    let mut previous_space = false;
    let mut previous_break = false;
    let mut preceded_by_ws = true;
    for (index, ch) in chars.iter().copied().enumerate() {
        let followed_by_ws = index + 1 >= chars.len() || is_ws(chars[index + 1]);
        if index == 0 {
            if "#,[]{}&*!|>'\"%@`".contains(ch) {
                block_indicators = true;
            }
            if (ch == '?' || ch == ':') && followed_by_ws {
                block_indicators = true;
            }
            if ch == '-' && followed_by_ws {
                block_indicators = true;
            }
        } else {
            if ch == ':' && followed_by_ws {
                block_indicators = true;
            }
            if ch == '#' && preceded_by_ws {
                block_indicators = true;
            }
        }
        if ch == '\n' || ch == '\u{85}' || ch == '\u{2028}' || ch == '\u{2029}' {
            line_breaks = true;
        }
        if !(ch == '\n' || ('\u{20}'..='\u{7e}').contains(&ch)) {
            special = true;
        }
        if ch == ' ' {
            if index == 0 {
                leading_space = true;
            }
            if index == chars.len() - 1 {
                trailing_space = true;
            }
            if previous_break {
                break_space = true;
            }
            previous_space = true;
            previous_break = false;
        } else if ch == '\n' {
            if index == 0 {
                leading_break = true;
            }
            if index == chars.len() - 1 {
                trailing_break = true;
            }
            if previous_space {
                space_break = true;
            }
            previous_space = false;
            previous_break = true;
        } else {
            previous_space = false;
            previous_break = false;
        }
        preceded_by_ws = is_ws(ch);
    }
    let mut allow_block_plain = true;
    let mut allow_single = true;
    if leading_space || leading_break || trailing_space || trailing_break {
        allow_block_plain = false;
    }
    if break_space {
        allow_block_plain = false;
        allow_single = false;
    }
    if space_break || special {
        allow_block_plain = false;
        allow_single = false;
    }
    if line_breaks || block_indicators {
        allow_block_plain = false;
    }
    (allow_block_plain, allow_single)
}

fn is_ws(ch: char) -> bool {
    ch == '\0' || ch == ' ' || ch == '\t' || ch == '\r' || ch == '\n'
}

fn needs_double_escape(ch: char) -> bool {
    ch == '"'
        || ch == '\\'
        || !('\u{20}'..='\u{7e}').contains(&ch)
}

fn double_escape(ch: char) -> String {
    match ch {
        '\0' => "\\0".into(),
        '\u{08}' => "\\b".into(),
        '\t' => "\\t".into(),
        '\n' => "\\n".into(),
        '\u{0c}' => "\\f".into(),
        '\r' => "\\r".into(),
        '"' => "\\\"".into(),
        '\\' => "\\\\".into(),
        c if (c as u32) <= 0xff => format!("\\x{:02X}", c as u32),
        c if (c as u32) <= 0xffff => format!("\\u{:04X}", c as u32),
        c => format!("\\U{:08X}", c as u32),
    }
}
