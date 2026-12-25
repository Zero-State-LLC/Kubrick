// Shared JSON, YAML, SHA-256, and CLI helpers for Kubrick Rust ports.
// No crates. YAML dump aims at PyYAML 6 safe_dump(..., sort_keys=False).

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<Value>),
    Map(Vec<(String, Value)>),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_map(&self) -> Option<&Vec<(String, Value)>> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }
    pub fn as_list(&self) -> Option<&Vec<Value>> {
        match self {
            Value::List(v) => Some(v),
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_map()?.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn get_str(&self, key: &str) -> String {
        match self.get(key) {
            Some(Value::Str(s)) => s.clone(),
            Some(Value::Int(n)) => n.to_string(),
            Some(Value::Float(n)) => format_float(*n),
            Some(Value::Bool(b)) => b.to_string(),
            _ => String::new(),
        }
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Int(n) => *n != 0,
            Value::Float(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(v) => !v.is_empty(),
            Value::Map(m) => !m.is_empty(),
        }
    }
}

pub fn map_set(map: &mut Vec<(String, Value)>, key: &str, value: Value) {
    if let Some(slot) = map.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value;
    } else {
        map.push((key.to_string(), value));
    }
}

pub fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => s.clone(),
        Value::List(_) | Value::Map(_) => dumps_indent2(v),
    }
}

pub fn format_float(n: f64) -> String {
    if n.fract() == 0.0 && n.is_finite() {
        format!("{:.1}", n)
    } else {
        let s = format!("{}", n);
        s
    }
}

// ---------- JSON ----------

pub fn parse_json(text: &str) -> Result<Value, String> {
    let mut p = JsonParser {
        b: text.as_bytes(),
        i: 0,
    };
    p.skip();
    let v = p.value()?;
    p.skip();
    Ok(v)
}

struct JsonParser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> JsonParser<'a> {
    fn skip(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn value(&mut self) -> Result<Value, String> {
        self.skip();
        if self.i >= self.b.len() {
            return Err("unexpected end of JSON".into());
        }
        match self.b[self.i] {
            b'n' => {
                self.expect(b"null")?;
                Ok(Value::Null)
            }
            b't' => {
                self.expect(b"true")?;
                Ok(Value::Bool(true))
            }
            b'f' => {
                self.expect(b"false")?;
                Ok(Value::Bool(false))
            }
            b'"' => Ok(Value::Str(self.string()?)),
            b'[' => self.array(),
            b'{' => self.object(),
            _ => self.number(),
        }
    }
    fn expect(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.b[self.i..].starts_with(lit) {
            self.i += lit.len();
            Ok(())
        } else {
            Err("invalid JSON literal".into())
        }
    }
    fn string(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            if c == b'"' {
                return Ok(out);
            }
            if c == b'\\' {
                if self.i >= self.b.len() {
                    break;
                }
                let e = self.b[self.i];
                self.i += 1;
                match e {
                    b'"' | b'\\' | b'/' => out.push(e as char),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if self.i + 4 <= self.b.len() {
                            let hex = std::str::from_utf8(&self.b[self.i..self.i + 4]).unwrap_or("0000");
                            if let Ok(cp) = u32::from_str_radix(hex, 16) {
                                if let Some(ch) = char::from_u32(cp) {
                                    out.push(ch);
                                }
                            }
                            self.i += 4;
                        }
                    }
                    _ => out.push(e as char),
                }
            } else {
                out.push(c as char);
                // handle utf-8 properly
                if c >= 0x80 {
                    out.pop();
                    let start = self.i - 1;
                    let mut end = self.i;
                    while end < self.b.len() && (self.b[end] & 0b1100_0000) == 0b1000_0000 {
                        end += 1;
                    }
                    if let Ok(s) = std::str::from_utf8(&self.b[start..end]) {
                        out.push_str(s);
                    }
                    self.i = end;
                }
            }
        }
        Err("unterminated JSON string".into())
    }
    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        if self.i < self.b.len() && (self.b[self.i] == b'-' || self.b[self.i] == b'+') {
            self.i += 1;
        }
        let mut is_float = false;
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        if self.i < self.b.len() && self.b[self.i] == b'.' {
            is_float = true;
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        if self.i < self.b.len() && (self.b[self.i] == b'e' || self.b[self.i] == b'E') {
            is_float = true;
            self.i += 1;
            if self.i < self.b.len() && (self.b[self.i] == b'+' || self.b[self.i] == b'-') {
                self.i += 1;
            }
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        let tok = std::str::from_utf8(&self.b[start..self.i]).unwrap_or("0");
        if is_float {
            tok.parse::<f64>()
                .map(Value::Float)
                .map_err(|e| e.to_string())
        } else {
            tok.parse::<i64>()
                .map(Value::Int)
                .map_err(|e| e.to_string())
        }
    }
    fn array(&mut self) -> Result<Value, String> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip();
        if self.i < self.b.len() && self.b[self.i] == b']' {
            self.i += 1;
            return Ok(Value::List(items));
        }
        loop {
            items.push(self.value()?);
            self.skip();
            if self.i < self.b.len() && self.b[self.i] == b',' {
                self.i += 1;
                continue;
            }
            if self.i < self.b.len() && self.b[self.i] == b']' {
                self.i += 1;
                return Ok(Value::List(items));
            }
            return Err("invalid JSON array".into());
        }
    }
    fn object(&mut self) -> Result<Value, String> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip();
        if self.i < self.b.len() && self.b[self.i] == b'}' {
            self.i += 1;
            return Ok(Value::Map(items));
        }
        loop {
            self.skip();
            if self.i >= self.b.len() || self.b[self.i] != b'"' {
                return Err("expected JSON object key".into());
            }
            let key = self.string()?;
            self.skip();
            if self.i < self.b.len() && self.b[self.i] == b':' {
                self.i += 1;
            }
            let val = self.value()?;
            items.push((key, val));
            self.skip();
            if self.i < self.b.len() && self.b[self.i] == b',' {
                self.i += 1;
                continue;
            }
            if self.i < self.b.len() && self.b[self.i] == b'}' {
                self.i += 1;
                return Ok(Value::Map(items));
            }
            return Err("invalid JSON object".into());
        }
    }
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn dumps_indent2(v: &Value) -> String {
    dump_json(v, 2, 0)
}

pub fn dumps_compact_sorted(v: &Value) -> String {
    dump_json_sorted(v, true)
}

fn dump_json(v: &Value, indent: usize, level: usize) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => {
            if n.fract() == 0.0 && n.is_finite() {
                format!("{:.1}", n)
            } else {
                format!("{}", n)
            }
        }
        Value::Str(s) => json_escape(s),
        Value::List(items) => {
            if items.is_empty() {
                return "[]".into();
            }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(indent * (level + 1)));
                out.push_str(&dump_json(item, indent, level + 1));
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&" ".repeat(indent * level));
            out.push(']');
            out
        }
        Value::Map(items) => {
            if items.is_empty() {
                return "{}".into();
            }
            let mut out = String::from("{\n");
            for (i, (k, val)) in items.iter().enumerate() {
                out.push_str(&" ".repeat(indent * (level + 1)));
                out.push_str(&json_escape(k));
                out.push_str(": ");
                out.push_str(&dump_json(val, indent, level + 1));
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&" ".repeat(indent * level));
            out.push('}');
            out
        }
    }
}

fn dump_json_sorted(v: &Value, compact: bool) -> String {
    match v {
        Value::Map(items) => {
            let mut keys: Vec<_> = items.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            let mut out = String::from("{");
            for (i, (k, val)) in keys.iter().enumerate() {
                if i > 0 {
                    out.push_str(if compact { "," } else { ", " });
                }
                out.push_str(&json_escape(k));
                out.push_str(if compact { ":" } else { ": " });
                out.push_str(&dump_json_sorted(val, compact));
            }
            out.push('}');
            out
        }
        Value::List(items) => {
            let mut out = String::from("[");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(if compact { "," } else { ", " });
                }
                out.push_str(&dump_json_sorted(item, compact));
            }
            out.push(']');
            out
        }
        other => dump_json(other, 0, 0),
    }
}

pub fn dumps_sorted_compact(v: &Value) -> String {
    dump_json_sorted(v, true)
}

pub fn dumps_sorted(v: &Value) -> String {
    dump_json_sorted(v, false)
}

pub fn dumps_indent2_sorted(v: &Value) -> String {
    dump_json_indent_sorted(v, 2, 0)
}

fn dump_json_indent_sorted(v: &Value, indent: usize, level: usize) -> String {
    match v {
        Value::Map(items) => {
            if items.is_empty() {
                return "{}".into();
            }
            let mut keys: Vec<_> = items.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(&b.0));
            let mut out = String::from("{\n");
            for (i, (k, val)) in keys.iter().enumerate() {
                out.push_str(&" ".repeat(indent * (level + 1)));
                out.push_str(&json_escape(k));
                out.push_str(": ");
                out.push_str(&dump_json_indent_sorted(val, indent, level + 1));
                if i + 1 < keys.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&" ".repeat(indent * level));
            out.push('}');
            out
        }
        Value::List(items) => {
            if items.is_empty() {
                return "[]".into();
            }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&" ".repeat(indent * (level + 1)));
                out.push_str(&dump_json_indent_sorted(item, indent, level + 1));
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&" ".repeat(indent * level));
            out.push(']');
            out
        }
        other => dump_json(other, 0, 0),
    }
}

// ---------- YAML load (JSON or indented YAML subset) ----------

pub fn load_mapping_file(path: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let value = if path.to_ascii_lowercase().ends_with(".json") {
        parse_json(&text)?
    } else if text.trim_start().starts_with('{') {
        parse_json(&text).or_else(|_| parse_yaml(&text))?
    } else {
        parse_yaml(&text)?
    };
    match value {
        Value::Null => Ok(Value::Map(vec![])),
        Value::Map(_) => Ok(stringify_keys(value)),
        _ => Err(format!("{path} must contain a mapping")),
    }
}

fn stringify_keys(v: Value) -> Value {
    match v {
        Value::Map(items) => Value::Map(
            items
                .into_iter()
                .map(|(k, val)| (k, stringify_keys(val)))
                .collect(),
        ),
        Value::List(items) => Value::List(items.into_iter().map(stringify_keys).collect()),
        other => other,
    }
}

pub fn parse_yaml(text: &str) -> Result<Value, String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    YAML_ANCHORS.with(|slot| slot.borrow_mut().clear());
    let value = parse_yaml_block(&lines, &mut i, 0)?;
    let anchors = YAML_ANCHORS.with(|slot| slot.borrow().clone());
    let mut anchors = anchors;
    Ok(resolve_yaml_anchors(value, &mut anchors))
}

thread_local! {
    static YAML_ANCHORS: std::cell::RefCell<Vec<(String, Value)>> = std::cell::RefCell::new(Vec::new());
}

fn resolve_yaml_anchors(value: Value, anchors: &mut Vec<(String, Value)>) -> Value {
    match value {
        Value::Str(text) if text.starts_with('*') && !text.contains(' ') => {
            let name = text[1..].to_string();
            anchors.iter().rev().find(|(n, _)| n == &name).map(|(_, v)| v.clone()).unwrap_or(Value::Str(text))
        }
        Value::Str(text) if text.starts_with('&') => {
            let mut parts = text.splitn(2, ' ');
            let name = parts.next().unwrap_or("").trim_start_matches('&').to_string();
            let rest = parts.next().unwrap_or("").trim();
            let resolved = if rest.is_empty() { Value::Null } else { parse_yaml_scalar(rest) };
            anchors.push((name, resolved.clone()));
            resolved
        }
        Value::List(items) => Value::List(items.into_iter().map(|item| resolve_yaml_anchors(item, anchors)).collect()),
        Value::Map(items) => {
            let mut out = Vec::new();
            for (key, val) in items {
                let resolved = match &val {
                    Value::Str(text) if text.starts_with('&') => {
                        let mut parts = text.splitn(2, ' ');
                        let name = parts.next().unwrap_or("").trim_start_matches('&').to_string();
                        let rest = parts.next().unwrap_or("").trim().to_string();
                        if rest.is_empty() {
                            // Anchor with the nested value on following lines. The nested
                            // value is already parsed; this branch is only a scalar anchor.
                            Value::Null
                        } else {
                            let parsed = parse_yaml_scalar(&rest);
                            anchors.push((name, parsed.clone()));
                            parsed
                        }
                    }
                    _ => resolve_yaml_anchors(val, anchors),
                };
                out.push((key, resolved));
            }
            Value::Map(out)
        }
        other => other,
    }
}

fn indent_of(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ').count()
}

fn parse_yaml_block(lines: &[&str], i: &mut usize, min_indent: usize) -> Result<Value, String> {
    while *i < lines.len() && (lines[*i].trim().is_empty() || lines[*i].trim_start().starts_with('#'))
    {
        *i += 1;
    }
    if *i >= lines.len() {
        return Ok(Value::Null);
    }
    let line = lines[*i];
    let ind = indent_of(line);
    if ind < min_indent {
        return Ok(Value::Null);
    }
    let trimmed = line.trim();
    if trimmed.starts_with("- ") || trimmed == "-" {
        let mut items = Vec::new();
        while *i < lines.len() {
            let cur = lines[*i];
            if cur.trim().is_empty() {
                *i += 1;
                continue;
            }
            let cind = indent_of(cur);
            if cind < ind {
                break;
            }
            let t = cur.trim();
            if !(t.starts_with("- ") || t == "-") {
                break;
            }
            let rest = if t == "-" { String::new() } else { strip_yaml_comment(t[2..].trim()) };
            *i += 1;
            if rest.is_empty() {
                items.push(parse_yaml_block(lines, i, cind + 1)?);
            } else if rest.starts_with('{') || rest.starts_with('[') {
                items.push(parse_yaml_scalar(&rest));
            } else if yaml_map_entry(&rest) && !rest.starts_with('\'') && !rest.starts_with('"') {
                // inline map start
                let mut map = Vec::new();
                parse_yaml_map_line(&rest, &mut map)?;
                // following deeper lines
                while *i < lines.len() {
                    let n = lines[*i];
                    if n.trim().is_empty() {
                        *i += 1;
                        continue;
                    }
                    if indent_of(n) <= cind {
                        break;
                    }
                    parse_yaml_map_continue(lines, i, cind + 1, &mut map)?;
                }
                items.push(Value::Map(map));
            } else {
                let folded = fold_yaml_value(lines, i, cind, &rest);
                items.push(parse_yaml_scalar(&folded));
            }
        }
        return Ok(Value::List(items));
    }
    let mut map = Vec::new();
    while *i < lines.len() {
        let cur = lines[*i];
        if cur.trim().is_empty() || cur.trim_start().starts_with('#') {
            *i += 1;
            continue;
        }
        let cind = indent_of(cur);
        if cind < min_indent {
            break;
        }
        if cind > ind && !map.is_empty() {
            break;
        }
        parse_yaml_map_continue(lines, i, min_indent, &mut map)?;
    }
    Ok(Value::Map(map))
}

fn parse_yaml_map_continue(
    lines: &[&str],
    i: &mut usize,
    min_indent: usize,
    map: &mut Vec<(String, Value)>,
) -> Result<(), String> {
    let cur = lines[*i];
    let cind = indent_of(cur);
    if cind < min_indent {
        return Ok(());
    }
    let t = strip_yaml_comment(cur.trim());
    *i += 1;
    if let Some((k, rest)) = split_yaml_key(&t) {
        let anchor_only = rest.starts_with('&') && !rest.contains(' ');
        if rest.is_empty() || anchor_only {
            let mut j = *i;
            while j < lines.len() && (lines[j].trim().is_empty() || lines[j].trim_start().starts_with('#')) {
                j += 1;
            }
            let val = if j < lines.len() {
                let nind = indent_of(lines[j]);
                let nt = lines[j].trim();
                if (nt.starts_with("- ") || nt == "-") && nind >= cind {
                    parse_yaml_block(lines, i, nind)?
                } else if nind > cind {
                    parse_yaml_block(lines, i, nind)?
                } else {
                    Value::Null
                }
            } else {
                Value::Null
            };
            if anchor_only {
                YAML_ANCHORS.with(|slot| slot.borrow_mut().push((rest[1..].to_string(), val.clone())));
            }
            map_set(map, &k, val);
        } else if rest.starts_with('&') && rest.contains(' ') {
            let mut parts = rest.splitn(2, ' ');
            let name = parts.next().unwrap_or("").trim_start_matches('&').to_string();
            let folded = fold_yaml_value(lines, i, cind, parts.next().unwrap_or("").trim());
            let parsed = parse_yaml_scalar(&folded);
            YAML_ANCHORS.with(|slot| slot.borrow_mut().push((name, parsed.clone())));
            map_set(map, &k, parsed);
        } else {
            let folded = fold_yaml_value(lines, i, cind, rest);
            map_set(map, &k, parse_yaml_scalar(&folded));
        }
    }
    Ok(())
}

fn fold_yaml_value(lines: &[&str], i: &mut usize, key_indent: usize, rest: &str) -> String {
    let mut value = rest.to_string();
    let quote = if rest.starts_with('\'') { Some('\'') } else if rest.starts_with('"') { Some('"') } else { None };
    loop {
        let closed = match quote {
            Some('\'') => single_quoted_closed(&value),
            Some('"') => value.len() >= 2 && value.ends_with('"') && !value.ends_with("\\\""),
            Some(_) => true,
            None => true,
        };
        if quote.is_some() && closed {
            break;
        }
        if *i >= lines.len() {
            break;
        }
        let next = lines[*i];
        if next.trim().is_empty() {
            if quote.is_none() {
                break;
            }
            *i += 1;
            value.push(' ');
            continue;
        }
        if indent_of(next) <= key_indent {
            break;
        }
        let piece = next.trim();
        if quote.is_none() && (piece.starts_with("- ") || piece == "-" || split_yaml_key(piece).is_some()) {
            break;
        }
        *i += 1;
        if !value.is_empty() && !value.ends_with(' ') {
            value.push(' ');
        }
        value.push_str(piece);
        if quote.is_none() {
            // Keep folding further plain continuation lines.
            continue;
        }
    }
    value
}

fn single_quoted_closed(value: &str) -> bool {
    if !value.starts_with('\'') || value.len() < 2 {
        return false;
    }
    let chars: Vec<char> = value.chars().collect();
    let mut i = 1;
    while i < chars.len() {
        if chars[i] == '\'' {
            if i + 1 < chars.len() && chars[i + 1] == '\'' {
                i += 2;
                continue;
            }
            return i == chars.len() - 1;
        }
        i += 1;
    }
    false
}

fn parse_yaml_map_line(rest: &str, map: &mut Vec<(String, Value)>) -> Result<(), String> {
    if let Some((k, v)) = split_yaml_key(rest) {
        if v.is_empty() {
            map_set(map, &k, Value::Null);
        } else {
            map_set(map, &k, parse_yaml_scalar(v));
        }
    }
    Ok(())
}

fn yaml_map_entry(t: &str) -> bool {
    split_yaml_key(t).is_some()
}

fn strip_yaml_comment(s: &str) -> String {
    let mut quote: Option<char> = None;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if ch == '\'' || ch == '"' {
            quote = Some(ch);
            i += 1;
            continue;
        }
        if ch == '#' && (i == 0 || chars[i - 1].is_whitespace()) {
            return chars[..i].iter().collect::<String>().trim_end().to_string();
        }
        i += 1;
    }
    s.trim().to_string()
}

fn split_yaml_key(t: &str) -> Option<(String, &str)> {
    let bytes = t.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i];
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if ch == b'\'' || ch == b'"' {
            quote = Some(ch);
            i += 1;
            continue;
        }
        if ch == b':' && (i + 1 == bytes.len() || bytes[i + 1] == b' ') {
            let key = t[..i].trim().trim_matches('\'').trim_matches('"').to_string();
            let rest = t[i + 1..].trim();
            return Some((key, rest));
        }
        i += 1;
    }
    None
}

fn unescape_yaml_double(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\\' || i + 1 >= chars.len() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let next = chars[i + 1];
        match next {
            '0' => out.push('\0'),
            'a' => out.push('\u{7}'),
            'b' => out.push('\u{8}'),
            't' | '\t' => out.push('\t'),
            'n' => out.push('\n'),
            'v' => out.push('\u{b}'),
            'f' => out.push('\u{c}'),
            'r' => out.push('\r'),
            'e' => out.push('\u{1b}'),
            ' ' => out.push(' '),
            '"' => out.push('"'),
            '/' => out.push('/'),
            '\\' => out.push('\\'),
            'N' => out.push('\u{85}'),
            '_' => out.push('\u{a0}'),
            'L' => out.push('\u{2028}'),
            'P' => out.push('\u{2029}'),
            'x' if i + 3 < chars.len() => {
                let hex: String = chars[i + 2..i + 4].iter().collect();
                if let Ok(n) = u32::from_str_radix(&hex, 16) {
                    if let Some(ch) = char::from_u32(n) { out.push(ch); }
                    i += 4;
                    continue;
                }
                out.push(next);
            }
            'u' if i + 5 < chars.len() => {
                let hex: String = chars[i + 2..i + 6].iter().collect();
                if let Ok(n) = u32::from_str_radix(&hex, 16) {
                    if let Some(ch) = char::from_u32(n) { out.push(ch); }
                    i += 6;
                    continue;
                }
                out.push(next);
            }
            'U' if i + 9 < chars.len() => {
                let hex: String = chars[i + 2..i + 10].iter().collect();
                if let Ok(n) = u32::from_str_radix(&hex, 16) {
                    if let Some(ch) = char::from_u32(n) { out.push(ch); }
                    i += 10;
                    continue;
                }
                out.push(next);
            }
            other => out.push(other),
        }
        i += 2;
    }
    out
}

fn parse_yaml_scalar(s: &str) -> Value {
    let t = s.trim();
    if t == "null" || t == "~" || t.is_empty() {
        return Value::Null;
    }
    if t == "true" || t == "True" {
        return Value::Bool(true);
    }
    if t == "false" || t == "False" {
        return Value::Bool(false);
    }
    if t.starts_with('[') && t.ends_with(']') {
        return parse_flow_list(t);
    }
    if t.starts_with('{') && t.ends_with('}') {
        return parse_flow_map(t);
    }
    if t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2 {
        return Value::Str(t[1..t.len() - 1].replace("''", "'"));
    }
    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        return Value::Str(unescape_yaml_double(&t[1..t.len() - 1]));
    }
    if let Ok(n) = t.parse::<i64>() {
        return Value::Int(n);
    }
    if matches!(t, ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "-.inf" | "-.Inf" | ".nan" | ".NaN" | ".NAN") {
        if let Ok(n) = t.replace(".inf", "inf").replace(".Inf", "inf").replace(".INF", "inf").replace(".nan", "nan").replace(".NaN", "nan").replace(".NAN", "nan").parse::<f64>() {
            return Value::Float(n);
        }
    }
    if t.contains('.') {
        if let Ok(n) = t.parse::<f64>() {
            return Value::Float(n);
        }
    }
    Value::Str(t.to_string())
}

fn split_flow_items(inner: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for ch in inner.chars() {
        if let Some(q) = quote {
            cur.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '[' | '{' => {
                depth += 1;
                cur.push(ch);
            }
            ']' | '}' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                let piece = cur.trim().to_string();
                if !piece.is_empty() {
                    items.push(piece);
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let piece = cur.trim().to_string();
    if !piece.is_empty() {
        items.push(piece);
    }
    items
}

fn parse_flow_list(t: &str) -> Value {
    let inner = t[1..t.len() - 1].trim();
    if inner.is_empty() {
        return Value::List(vec![]);
    }
    Value::List(split_flow_items(inner).into_iter().map(|item| parse_yaml_scalar(&item)).collect())
}

fn parse_flow_map(t: &str) -> Value {
    let inner = t[1..t.len() - 1].trim();
    if inner.is_empty() {
        return Value::Map(vec![]);
    }
    let mut map = Vec::new();
    for item in split_flow_items(inner) {
        if let Some((k, v)) = split_yaml_key(&item) {
            map_set(&mut map, &k, parse_yaml_scalar(v));
        }
    }
    Value::Map(map)
}

// ---------- YAML dump (PyYAML safe_dump subset) ----------

pub fn yaml_safe_dump(v: &Value) -> String {
    let mut out = String::new();
    dump_yaml(v, 0, &mut out, true);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn wrap_yaml_line(s: &str, first_prefix: usize, indent: usize) -> String {
    if first_prefix + s.len() <= 80 || s.contains('\n') {
        return s.to_string();
    }
    let mut out = String::new();
    let mut line = String::new();
    let mut prefix = first_prefix;
    for word in s.split(' ') {
        if line.is_empty() {
            line.push_str(word);
        } else if prefix + line.len() <= 80 {
            line.push(' ');
            line.push_str(word);
        } else {
            if !out.is_empty() {
                out.push('\n');
                out.push_str(&" ".repeat(indent + 2));
            }
            out.push_str(&line);
            line = word.to_string();
            prefix = indent + 2;
        }
    }
    if !line.is_empty() {
        if !out.is_empty() {
            out.push('\n');
            out.push_str(&" ".repeat(indent + 2));
        }
        out.push_str(&line);
    }
    out
}

fn yaml_needs_quote(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "null" | "~" | "true" | "false" | "yes" | "no" | "on" | "off" | "y" | "n"
    ) {
        return true;
    }
    if s.parse::<f64>().is_ok() {
        return true;
    }
    if s.starts_with(' ') || s.ends_with(' ') {
        return true;
    }
    if s.contains(": ") || s.ends_with(':') || s.contains(" #") || s.starts_with('-') || s.starts_with('?') {
        return true;
    }
    if s.contains('\n') || s.contains('\'') {
        return true;
    }
    false
}

fn yaml_scalar(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => format_float(*n),
        Value::Str(s) => {
            if yaml_needs_quote(s) {
                format!("'{}'", s.replace('\'', "''"))
            } else {
                s.clone()
            }
        }
        _ => String::new(),
    }
}

fn dump_yaml(v: &Value, indent: usize, out: &mut String, top: bool) {
    match v {
        Value::Map(items) => {
            if items.is_empty() {
                out.push_str("{}");
                if top {
                    out.push('\n');
                }
                return;
            }
            for (k, val) in items {
                out.push_str(&" ".repeat(indent));
                if yaml_needs_quote(k) {
                    out.push_str(&format!("'{}'", k.replace('\'', "''")));
                } else {
                    out.push_str(k);
                }
                out.push(':');
                match val {
                    Value::Map(m) if m.is_empty() => {
                        out.push_str(" {}\n");
                    }
                    Value::List(l) if l.is_empty() => {
                        out.push_str(" []\n");
                    }
                    Value::Map(_) | Value::List(_) => {
                        out.push('\n');
                        dump_yaml(val, indent + 2, out, false);
                    }
                    other => {
                        let prefix_len = indent + k.len() + 2;
                        out.push(' ');
                        out.push_str(&wrap_yaml_line(&yaml_scalar(other), prefix_len, indent));
                        out.push('\n');
                    }
                }
            }
        }
        Value::List(items) => {
            if items.is_empty() {
                out.push_str("[]");
                if top {
                    out.push('\n');
                }
                return;
            }
            for item in items {
                // PyYAML default: list items stay at the parent indent.
                out.push_str(&" ".repeat(indent.saturating_sub(2)));
                out.push('-');
                match item {
                    Value::Map(m) if m.is_empty() => out.push_str(" {}\n"),
                    Value::List(l) if l.is_empty() => out.push_str(" []\n"),
                    Value::Map(m) => {
                        // PyYAML puts the first mapping key on the dash line.
                        let (first_k, first_v) = &m[0];
                        out.push(' ');
                        if yaml_needs_quote(first_k) {
                            out.push_str(&format!("'{}'", first_k.replace('\'', "''")));
                        } else {
                            out.push_str(first_k);
                        }
                        out.push(':');
                        match first_v {
                            Value::Map(inner) if inner.is_empty() => out.push_str(" {}\n"),
                            Value::List(inner) if inner.is_empty() => out.push_str(" []\n"),
                            Value::Map(_) | Value::List(_) => {
                                out.push('\n');
                                dump_yaml(first_v, indent + 2, out, false);
                            }
                            other => {
                                out.push(' ');
                                out.push_str(&wrap_yaml_line(&yaml_scalar(other), indent + first_k.len() + 2, indent.saturating_sub(2)));
                                out.push('\n');
                            }
                        }
                        if m.len() > 1 {
                            dump_yaml(&Value::Map(m[1..].to_vec()), indent, out, false);
                        }
                    }
                    Value::List(_) => {
                        out.push('\n');
                        dump_yaml(item, indent, out, false);
                    }
                    other => {
                        let item_indent = indent.saturating_sub(2);
                        out.push(' ');
                        out.push_str(&wrap_yaml_line(&yaml_scalar(other), item_indent + 2, item_indent));
                        out.push('\n');
                    }
                }
            }
        }
        other => {
            out.push_str(&yaml_scalar(other));
            out.push('\n');
        }
    }
}

// ---------- SHA-256 ----------

pub fn sha256_hex(data: &[u8]) -> String {
    let hash = sha256(data);
    hash.iter().map(|b| format!("{:02x}", b)).collect()
}

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let k: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            let mut buf = [0u8; 4];
            buf.copy_from_slice(&chunk[i * 4..i * 4 + 4]);
            w[i] = u32::from_be_bytes(buf);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

// ---------- CLI / FS ----------

pub fn args() -> Vec<String> {
    env::args().collect()
}

pub fn skill_root() -> PathBuf {
    if let Ok(v) = env::var("KUBRICK_SKILL_ROOT") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    let mut cur = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if cur.join("SKILL.md").is_file() && cur.join("VERSION").is_file() {
            return cur;
        }
        if !cur.pop() {
            break;
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn write_text(path: &str, text: &str) -> io::Result<()> {
    if let Some(parent) = Path::new(path).parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text)
}

pub fn flag_value(args: &[String], name: &str) -> Option<String> {
    let mut i = 1;
    while i < args.len() {
        if args[i] == name {
            return args.get(i + 1).cloned();
        }
        if let Some(rest) = args[i].strip_prefix(&format!("{name}=")) {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

pub fn flag_present(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

pub fn eprint_line(s: &str) {
    let _ = writeln!(io::stderr(), "{s}");
}

#[allow(dead_code)]
fn _keep_btreemap() -> BTreeMap<String, String> {
    BTreeMap::new()
}
