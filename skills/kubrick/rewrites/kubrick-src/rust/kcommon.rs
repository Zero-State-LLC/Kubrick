// Shared std-only helpers for Kubrick CLI/tool ports.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(v) => Some(v),
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_object()
            .and_then(|pairs| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v))
    }
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(|v| v.as_str())
    }
    pub fn is_object(&self) -> bool {
        matches!(self, Json::Object(_))
    }
    pub fn is_array(&self) -> bool {
        matches!(self, Json::Array(_))
    }
    pub fn is_str(&self) -> bool {
        matches!(self, Json::Str(_))
    }
}

pub fn parse_json(text: &str) -> Result<Json, String> {
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
    };
    p.skip();
    let v = p.value()?;
    p.skip();
    if p.i != p.b.len() {
        return Err("trailing data".into());
    }
    Ok(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn skip(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn peek(&self) -> u8 {
        if self.i < self.b.len() {
            self.b[self.i]
        } else {
            0
        }
    }
    fn value(&mut self) -> Result<Json, String> {
        self.skip();
        match self.peek() {
            b'n' => self.lit(b"null", Json::Null),
            b't' => self.lit(b"true", Json::Bool(true)),
            b'f' => self.lit(b"false", Json::Bool(false)),
            b'"' => Ok(Json::Str(self.string()?)),
            b'[' => self.array(),
            b'{' => self.object(),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err("invalid json".into()),
        }
    }
    fn lit(&mut self, lit: &[u8], v: Json) -> Result<Json, String> {
        if self.b[self.i..].starts_with(lit) {
            self.i += lit.len();
            Ok(v)
        } else {
            Err("invalid json literal".into())
        }
    }
    fn string(&mut self) -> Result<String, String> {
        if self.peek() != b'"' {
            return Err("expected string".into());
        }
        self.i += 1;
        let mut out = String::new();
        while self.i < self.b.len() {
            let c = self.b[self.i];
            self.i += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.i >= self.b.len() {
                        return Err("bad escape".into());
                    }
                    let e = self.b[self.i];
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self.hex4()?;
                            if (0xD800..=0xDBFF).contains(&hex) {
                                if self.i + 1 < self.b.len()
                                    && self.b[self.i] == b'\\'
                                    && self.b[self.i + 1] == b'u'
                                {
                                    self.i += 2;
                                    let low = self.hex4()?;
                                    let cp = 0x10000
                                        + (((hex as u32) - 0xD800) << 10)
                                        + ((low as u32) - 0xDC00);
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    }
                                }
                            } else if let Some(ch) = char::from_u32(hex as u32) {
                                out.push(ch);
                            }
                        }
                        _ => return Err("bad escape".into()),
                    }
                }
                _ => {
                    let start = self.i - 1;
                    let width = utf8_width(c);
                    if start + width > self.b.len() {
                        return Err("bad utf8".into());
                    }
                    let s = std::str::from_utf8(&self.b[start..start + width])
                        .map_err(|_| "bad utf8")?;
                    out.push_str(s);
                    self.i = start + width;
                }
            }
        }
        Err("unterminated string".into())
    }
    fn hex4(&mut self) -> Result<u16, String> {
        if self.i + 4 > self.b.len() {
            return Err("bad unicode".into());
        }
        let s = std::str::from_utf8(&self.b[self.i..self.i + 4]).map_err(|_| "bad unicode")?;
        self.i += 4;
        u16::from_str_radix(s, 16).map_err(|_| "bad unicode".into())
    }
    fn array(&mut self) -> Result<Json, String> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip();
        if self.peek() == b']' {
            self.i += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip();
            match self.peek() {
                b',' => {
                    self.i += 1;
                }
                b']' => {
                    self.i += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err("expected comma or ]".into()),
            }
        }
    }
    fn object(&mut self) -> Result<Json, String> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip();
        if self.peek() == b'}' {
            self.i += 1;
            return Ok(Json::Object(items));
        }
        loop {
            self.skip();
            let k = self.string()?;
            self.skip();
            if self.peek() != b':' {
                return Err("expected colon".into());
            }
            self.i += 1;
            let v = self.value()?;
            items.push((k, v));
            self.skip();
            match self.peek() {
                b',' => {
                    self.i += 1;
                }
                b'}' => {
                    self.i += 1;
                    return Ok(Json::Object(items));
                }
                _ => return Err("expected comma or }".into()),
            }
        }
    }
    fn number(&mut self) -> Result<Json, String> {
        let start = self.i;
        if self.peek() == b'-' {
            self.i += 1;
        }
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        let mut is_float = false;
        if self.peek() == b'.' {
            is_float = true;
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        if matches!(self.peek(), b'e' | b'E') {
            is_float = true;
            self.i += 1;
            if matches!(self.peek(), b'+' | b'-') {
                self.i += 1;
            }
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).map_err(|_| "bad number")?;
        if is_float {
            s.parse::<f64>()
                .map(Json::Float)
                .map_err(|_| "bad number".into())
        } else {
            match s.parse::<i64>() {
                Ok(n) => Ok(Json::Int(n)),
                Err(_) => s
                    .parse::<f64>()
                    .map(Json::Float)
                    .map_err(|_| "bad number".into()),
            }
        }
    }
}

fn utf8_width(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b < 0xE0 {
        2
    } else if b < 0xF0 {
        3
    } else {
        4
    }
}

pub fn dumps(v: &Json) -> String {
    dumps_opts(v, false, None)
}

pub fn dumps_sorted(v: &Json) -> String {
    dumps_opts(v, true, None)
}

pub fn dumps_indent(v: &Json, indent: usize, sort_keys: bool) -> String {
    dumps_opts(v, sort_keys, Some(indent))
}

fn dumps_opts(v: &Json, sort_keys: bool, indent: Option<usize>) -> String {
    let mut out = String::new();
    write_json(&mut out, v, sort_keys, indent, 0);
    out
}

fn write_json(out: &mut String, v: &Json, sort_keys: bool, indent: Option<usize>, level: usize) {
    match v {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Int(n) => out.push_str(&n.to_string()),
        Json::Float(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                out.push_str(&format!("{:.1}", n));
            } else {
                out.push_str(&n.to_string());
            }
        }
        Json::Str(s) => write_json_str(out, s),
        Json::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            if let Some(ind) = indent {
                out.push('\n');
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&" ".repeat(ind * (level + 1)));
                    write_json(out, item, sort_keys, indent, level + 1);
                    if i + 1 != items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&" ".repeat(ind * level));
            } else {
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_json(out, item, sort_keys, indent, level);
                }
            }
            out.push(']');
        }
        Json::Object(pairs) => {
            if pairs.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut ordered: Vec<&(String, Json)> = pairs.iter().collect();
            if sort_keys {
                ordered.sort_by(|a, b| a.0.cmp(&b.0));
            }
            out.push('{');
            if let Some(ind) = indent {
                out.push('\n');
                for (i, (k, val)) in ordered.iter().enumerate() {
                    out.push_str(&" ".repeat(ind * (level + 1)));
                    write_json_str(out, k);
                    out.push_str(": ");
                    write_json(out, val, sort_keys, indent, level + 1);
                    if i + 1 != ordered.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                out.push_str(&" ".repeat(ind * level));
            } else {
                for (i, (k, val)) in ordered.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_json_str(out, k);
                    out.push_str(": ");
                    write_json(out, val, sort_keys, indent, level);
                }
            }
            out.push('}');
        }
    }
}

fn write_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn skill_root() -> PathBuf {
    if let Ok(v) = env::var("KUBRICK_REWRITE_ROOT") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    let mut cur = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if cur.join("SKILL.md").is_file() && cur.join("src/kubrick").is_dir() {
            return cur;
        }
        if !cur.pop() {
            break;
        }
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn load_manifest(root: &Path) -> Result<Json, String> {
    let path = root.join("kubrick.manifest.yaml");
    let text = fs::read_to_string(&path).map_err(|e| format!("manifest missing: {e}"))?;
    parse_json(&text)
}

pub fn pad(s: &str, width: usize) -> String {
    if s.len() >= width {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(width - s.len()))
    }
}

pub fn sorted_keys(obj: &Json) -> Vec<String> {
    let mut keys: Vec<String> = obj
        .as_object()
        .map(|p| p.iter().map(|(k, _)| k.clone()).collect())
        .unwrap_or_default();
    keys.sort();
    keys
}

pub fn python() -> String {
    env::var("KUBRICK_PYTHON").unwrap_or_else(|_| "python3".into())
}

pub fn run_inherit(args: &[String], cwd: &Path, extra_env: &[(&str, &str)]) -> i32 {
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..]).current_dir(cwd);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    match cmd.status() {
        Ok(st) => st.code().unwrap_or(1),
        Err(_) => 1,
    }
}

pub fn run_capture(args: &[String], cwd: &Path) -> (i32, String, String) {
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..])
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match cmd.output() {
        Ok(out) => (
            out.status.code().unwrap_or(1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        Err(e) => (1, String::new(), e.to_string()),
    }
}

pub fn eprint_exit(msg: &str, code: i32) -> ! {
    let _ = writeln!(io::stderr(), "{msg}");
    std::process::exit(code);
}

pub fn telemetry_state_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_STATE_HOME") {
        let t = xdg.trim();
        if !t.is_empty() && Path::new(t).is_absolute() {
            return PathBuf::from(t).join("kubrick").join("telemetry");
        }
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home)
        .join(".local")
        .join("state")
        .join("kubrick")
        .join("telemetry")
}

pub fn sqlite_query(db: &Path, sql: &str) -> Result<String, String> {
    let out = Command::new("sqlite3")
        .args(["-batch", "-noheader", db.to_str().unwrap_or(""), sql])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn read_stdin() -> String {
    let mut s = String::new();
    let _ = io::stdin().read_to_string(&mut s);
    s
}

pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim_matches(|c| c == '[' || c == ']');
    if h.eq_ignore_ascii_case("localhost") {
        return true;
    }
    h.parse::<std::net::IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

pub fn parse_url_host(url: &str) -> Option<(String, String, Option<u16>, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let hostport = auth.rsplit('@').next().unwrap_or(auth);
    let (host, port) = if hostport.starts_with('[') {
        let end = hostport.find(']')?;
        let host = hostport[1..end].to_string();
        let port = hostport[end + 1..]
            .strip_prefix(':')
            .and_then(|p| p.parse().ok());
        (host, port)
    } else if let Some((h, p)) = hostport.rsplit_once(':') {
        if p.chars().all(|c| c.is_ascii_digit()) {
            (h.to_string(), p.parse().ok())
        } else {
            (hostport.to_string(), None)
        }
    } else {
        (hostport.to_string(), None)
    };
    Some((scheme.to_string(), host, port, path.to_string()))
}

// Minimal YAML subset: mappings, lists of mappings, quoted/plain scalars, comments.
pub fn parse_yaml(text: &str) -> Result<Json, String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    parse_yaml_block(&lines, &mut i, 0)
}

fn yaml_indent(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ').count()
}

fn yaml_skip(lines: &[&str], i: &mut usize) {
    while *i < lines.len() {
        let t = lines[*i].trim();
        if t.is_empty() || t.starts_with('#') {
            *i += 1;
        } else {
            break;
        }
    }
}

fn parse_yaml_block(lines: &[&str], i: &mut usize, min_indent: usize) -> Result<Json, String> {
    yaml_skip(lines, i);
    if *i >= lines.len() {
        return Ok(Json::Null);
    }
    let line = lines[*i];
    let ind = yaml_indent(line);
    if ind < min_indent {
        return Ok(Json::Null);
    }
    let trimmed = line.trim();
    if trimmed.starts_with("- ") || trimmed == "-" {
        parse_yaml_list(lines, i, ind)
    } else if trimmed.contains(':') {
        parse_yaml_map(lines, i, ind)
    } else {
        *i += 1;
        Ok(yaml_scalar(trimmed))
    }
}

fn parse_yaml_map(lines: &[&str], i: &mut usize, indent: usize) -> Result<Json, String> {
    let mut pairs = Vec::new();
    while *i < lines.len() {
        yaml_skip(lines, i);
        if *i >= lines.len() {
            break;
        }
        let line = lines[*i];
        let ind = yaml_indent(line);
        if ind < indent {
            break;
        }
        if ind > indent {
            break;
        }
        let trimmed = line.trim();
        if trimmed.starts_with("- ") {
            break;
        }
        let Some((k, rest)) = split_yaml_key(trimmed) else {
            break;
        };
        *i += 1;
        let val = if rest.is_empty() {
            yaml_skip(lines, i);
            if *i < lines.len() {
                let nind = yaml_indent(lines[*i]);
                let nt = lines[*i].trim();
                if nind > indent || (nind == indent && (nt.starts_with("- ") || nt == "-")) {
                    parse_yaml_block(lines, i, nind)?
                } else {
                    Json::Null
                }
            } else {
                Json::Null
            }
        } else {
            yaml_scalar(rest)
        };
        pairs.push((k, val));
    }
    Ok(Json::Object(pairs))
}

fn parse_yaml_list(lines: &[&str], i: &mut usize, indent: usize) -> Result<Json, String> {
    let mut items = Vec::new();
    while *i < lines.len() {
        yaml_skip(lines, i);
        if *i >= lines.len() {
            break;
        }
        let line = lines[*i];
        let ind = yaml_indent(line);
        if ind < indent {
            break;
        }
        let trimmed = line.trim();
        if !(trimmed.starts_with("- ") || trimmed == "-") {
            break;
        }
        let rest = trimmed.strip_prefix('-').unwrap_or("").trim();
        *i += 1;
        if rest.is_empty() {
            items.push(parse_yaml_block(lines, i, indent + 1)?);
        } else if rest.contains(':') && !rest.starts_with('\'') && !rest.starts_with('"') {
            let mut pairs = Vec::new();
            if let Some((k, v)) = split_yaml_key(rest) {
                let val = if v.is_empty() {
                    yaml_skip(lines, i);
                    if *i < lines.len() {
                        let nind = yaml_indent(lines[*i]);
                        let nt = lines[*i].trim();
                        if nind > indent || (nind == indent && (nt.starts_with("- ") || nt == "-")) {
                            parse_yaml_block(lines, i, nind)?
                        } else {
                            Json::Null
                        }
                    } else {
                        Json::Null
                    }
                } else {
                    yaml_scalar(v)
                };
                pairs.push((k, val));
            }
            while *i < lines.len() {
                yaml_skip(lines, i);
                if *i >= lines.len() {
                    break;
                }
                let nind = yaml_indent(lines[*i]);
                if nind <= indent {
                    break;
                }
                let nt = lines[*i].trim();
                if nt.starts_with("- ") {
                    break;
                }
                if let Some((k, v)) = split_yaml_key(nt) {
                    *i += 1;
                    let val = if v.is_empty() {
                        yaml_skip(lines, i);
                        if *i < lines.len() {
                            let cind = yaml_indent(lines[*i]);
                            let ct = lines[*i].trim();
                            if cind > nind || (cind == nind && (ct.starts_with("- ") || ct == "-"))
                            {
                                parse_yaml_block(lines, i, cind)?
                            } else {
                                Json::Null
                            }
                        } else {
                            Json::Null
                        }
                    } else {
                        yaml_scalar(v)
                    };
                    pairs.push((k, val));
                } else {
                    break;
                }
            }
            items.push(Json::Object(pairs));
        } else {
            items.push(yaml_scalar(rest));
        }
    }
    Ok(Json::Array(items))
}

fn split_yaml_key(s: &str) -> Option<(String, &str)> {
    let idx = s.find(':')?;
    let key = s[..idx].trim().trim_matches(|c| c == '"' || c == '\'').to_string();
    let rest = s[idx + 1..].trim();
    Some((key, rest))
}

fn yaml_scalar(s: &str) -> Json {
    let t = s.trim();
    if t == "true" || t == "True" {
        return Json::Bool(true);
    }
    if t == "false" || t == "False" {
        return Json::Bool(false);
    }
    if t == "null" || t == "~" || t.is_empty() {
        return Json::Null;
    }
    if (t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"')) {
        return Json::Str(t[1..t.len() - 1].to_string());
    }
    if let Ok(n) = t.parse::<i64>() {
        return Json::Int(n);
    }
    if let Ok(n) = t.parse::<f64>() {
        if t.contains('.') {
            return Json::Float(n);
        }
    }
    Json::Str(t.to_string())
}

pub fn json_from_map(map: BTreeMap<String, Json>) -> Json {
    Json::Object(map.into_iter().collect())
}
