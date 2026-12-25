use crate::value::{json_number, Value};

pub fn parse(text: &str) -> Result<Value, String> {
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
    };
    p.skip();
    let v = p.value()?;
    p.skip();
    if p.i != p.b.len() {
        return Err("trailing JSON data".into());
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
    fn value(&mut self) -> Result<Value, String> {
        self.skip();
        match self.peek() {
            b'n' => self.lit(b"null", Value::Null),
            b't' => self.lit(b"true", Value::Bool(true)),
            b'f' => self.lit(b"false", Value::Bool(false)),
            b'"' => Ok(Value::Str(self.string()?)),
            b'[' => self.array(),
            b'{' => self.object(),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(format!("invalid JSON at {}", self.i)),
        }
    }
    fn lit(&mut self, s: &[u8], v: Value) -> Result<Value, String> {
        if self.b[self.i..].starts_with(s) {
            self.i += s.len();
            Ok(v)
        } else {
            Err("invalid JSON literal".into())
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
            if c == b'"' {
                return Ok(out);
            }
            if c == b'\\' {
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
                        if self.i + 4 > self.b.len() {
                            return Err("bad unicode escape".into());
                        }
                        let hex = std::str::from_utf8(&self.b[self.i..self.i + 4])
                            .map_err(|_| "bad unicode")?;
                        let cp = u32::from_str_radix(hex, 16).map_err(|_| "bad unicode")?;
                        self.i += 4;
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        }
                    }
                    _ => return Err("bad escape".into()),
                }
            } else {
                out.push(c as char);
                if c >= 0x80 {
                    // rebuild utf8 properly
                    out.pop();
                    let start = self.i - 1;
                    let s = std::str::from_utf8(&self.b[start..])
                        .map_err(|_| "invalid utf8")?;
                    let ch = s.chars().next().unwrap();
                    out.push(ch);
                    self.i = start + ch.len_utf8();
                }
            }
        }
        Err("unterminated string".into())
    }
    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        if self.peek() == b'-' {
            self.i += 1;
        }
        while matches!(self.peek(), b'0'..=b'9') {
            self.i += 1;
        }
        let mut is_float = false;
        if self.peek() == b'.' {
            is_float = true;
            self.i += 1;
            while matches!(self.peek(), b'0'..=b'9') {
                self.i += 1;
            }
        }
        if matches!(self.peek(), b'e' | b'E') {
            is_float = true;
            self.i += 1;
            if matches!(self.peek(), b'+' | b'-') {
                self.i += 1;
            }
            while matches!(self.peek(), b'0'..=b'9') {
                self.i += 1;
            }
        }
        let text = std::str::from_utf8(&self.b[start..self.i]).unwrap();
        if is_float {
            Ok(Value::Float(text.parse().map_err(|_| "bad number")?))
        } else {
            match text.parse::<i64>() {
                Ok(n) => Ok(Value::Int(n)),
                Err(_) => Ok(Value::Float(text.parse().map_err(|_| "bad number")?)),
            }
        }
    }
    fn array(&mut self) -> Result<Value, String> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip();
        if self.peek() == b']' {
            self.i += 1;
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip();
            if self.peek() == b',' {
                self.i += 1;
                continue;
            }
            if self.peek() == b']' {
                self.i += 1;
                return Ok(Value::Array(items));
            }
            return Err("expected comma or ]".into());
        }
    }
    fn object(&mut self) -> Result<Value, String> {
        self.i += 1;
        let mut items = Vec::new();
        self.skip();
        if self.peek() == b'}' {
            self.i += 1;
            return Ok(Value::Object(items));
        }
        loop {
            self.skip();
            let key = self.string()?;
            self.skip();
            if self.peek() != b':' {
                return Err("expected colon".into());
            }
            self.i += 1;
            let val = self.value()?;
            items.push((key, val));
            self.skip();
            if self.peek() == b',' {
                self.i += 1;
                continue;
            }
            if self.peek() == b'}' {
                self.i += 1;
                return Ok(Value::Object(items));
            }
            return Err("expected comma or }".into());
        }
    }
}

pub fn dumps(v: &Value, indent: usize, sort_keys: bool, compact: bool, ensure_ascii: bool) -> String {
    dumps_at(v, indent, sort_keys, compact, ensure_ascii, 0)
}

fn dumps_at(
    v: &Value,
    indent: usize,
    sort_keys: bool,
    compact: bool,
    ensure_ascii: bool,
    level: usize,
) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => json_number(*n),
        Value::Str(s) => escape(s, ensure_ascii),
        Value::Array(items) => {
            if items.is_empty() {
                return "[]".into();
            }
            let mut out = String::from("[");
            if !compact && indent > 0 {
                out.push('\n');
            }
            for (i, item) in items.iter().enumerate() {
                if !compact && indent > 0 {
                    out.push_str(&" ".repeat((level + 1) * indent));
                }
                out.push_str(&dumps_at(item, indent, sort_keys, compact, ensure_ascii, level + 1));
                if i + 1 < items.len() {
                    out.push(',');
                    if indent > 0 && !compact {
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                }
            }
            if !compact && indent > 0 {
                out.push('\n');
                out.push_str(&" ".repeat(level * indent));
            }
            out.push(']');
            out
        }
        Value::Object(items) => {
            if items.is_empty() {
                return "{}".into();
            }
            let mut order: Vec<usize> = (0..items.len()).collect();
            if sort_keys {
                order.sort_by(|&a, &b| items[a].0.cmp(&items[b].0));
            }
            let mut out = String::from("{");
            if !compact && indent > 0 {
                out.push('\n');
            }
            for (k, idx) in order.iter().enumerate() {
                if !compact && indent > 0 {
                    out.push_str(&" ".repeat((level + 1) * indent));
                }
                out.push_str(&escape(&items[*idx].0, ensure_ascii));
                out.push(':');
                if !compact {
                    out.push(' ');
                }
                out.push_str(&dumps_at(
                    &items[*idx].1,
                    indent,
                    sort_keys,
                    compact,
                    ensure_ascii,
                    level + 1,
                ));
                if k + 1 < order.len() {
                    out.push(',');
                    if indent > 0 && !compact {
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                }
            }
            if !compact && indent > 0 {
                out.push('\n');
                out.push_str(&" ".repeat(level * indent));
            }
            out.push('}');
            out
        }
    }
}

pub fn dumps_indent2(v: &Value) -> String {
    dumps(v, 2, false, false, true)
}

pub fn dumps_indent2_unicode(v: &Value) -> String {
    dumps(v, 2, false, false, false)
}

pub fn dumps_indent2_sorted(v: &Value) -> String {
    dumps(v, 2, true, false, true)
}

pub fn dumps_indent2_sorted_unicode(v: &Value) -> String {
    dumps(v, 2, true, false, false)
}

pub fn dumps_canonical(v: &Value) -> String {
    dumps(v, 0, true, false, true)
}

pub fn dumps_canonical_unicode(v: &Value) -> String {
    dumps(v, 0, true, false, false)
}

pub fn dumps_python_canonical(v: &Value) -> String {
    python_canonical(v)
}

fn python_canonical(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => crate::value::json_number(*n),
        Value::Str(s) => escape(s, false),
        Value::Array(items) => {
            let inner = items.iter().map(python_canonical).collect::<Vec<_>>().join(",");
            format!("[{inner}]")
        }
        Value::Object(items) => {
            let mut order: Vec<usize> = (0..items.len()).collect();
            order.sort_by(|&a, &b| items[a].0.cmp(&items[b].0));
            let inner = order
                .iter()
                .map(|&i| format!("{}:{}", escape(&items[i].0, false), python_canonical(&items[i].1)))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{{inner}}}")
        }
    }
}

fn escape(s: &str, ensure_ascii: bool) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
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
