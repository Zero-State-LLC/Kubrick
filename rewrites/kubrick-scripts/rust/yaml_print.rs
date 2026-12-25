fn pyyaml_plain_ok(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    if matches!(lower.as_str(), "null" | "~" | "true" | "false" | "yes" | "no" | "on" | "off" | "y" | "n") {
        return false;
    }
    if s.contains('.') || matches!(s, ".inf" | ".nan" | "+.inf" | "-.inf") {
        if s.parse::<f64>().is_ok() || matches!(s, ".inf" | ".nan" | "+.inf" | "-.inf" | ".Inf" | ".NaN") {
            return false;
        }
    }
    if s.split(':').count() == 2 && s.split(':').all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit())) {
        return false;
    }
    if s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' && s.bytes().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit()) {
        return false;
    }
    if s.len() > 1 && s.starts_with('0') && s.chars().all(|ch| ch.is_ascii_digit()) {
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

fn yaml_break(ch: char) -> bool {
    matches!(ch, '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn yaml_white(ch: char) -> bool {
    matches!(ch, '\0' | ' ' | '\t' | '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn yaml_unicode_ok(ch: char) -> bool {
    let n = ch as u32;
    ch == '\u{85}'
        || (0xA0..=0xD7FF).contains(&n)
        || (0xE000..=0xFFFD).contains(&n)
        || (0x10000..0x10FFFF).contains(&n)
}

struct ScalarStyle {
    plain: bool,
    single: bool,
}

fn analyze_yaml_scalar(s: &str) -> ScalarStyle {
    if s.is_empty() {
        return ScalarStyle { plain: false, single: true };
    }
    let chars: Vec<char> = s.chars().collect();
    let mut block_indicators = false;
    let mut line_breaks = false;
    let mut special = false;
    let mut leading_space = false;
    let mut leading_break = false;
    let mut trailing_space = false;
    let mut trailing_break = false;
    let mut break_space = false;
    let mut space_break = false;
    if s.starts_with("---") || s.starts_with("...") {
        block_indicators = true;
    }
    let mut preceded_by_whitespace = true;
    let mut previous_space = false;
    let mut previous_break = false;
    for (index, ch) in chars.iter().copied().enumerate() {
        let followed = index + 1 >= chars.len() || yaml_white(chars[index + 1]);
        if index == 0 {
            if matches!(ch, '#' | ',' | '[' | ']' | '{' | '}' | '&' | '*' | '!' | '|' | '>' | '\'' | '"' | '%' | '@' | '`') {
                block_indicators = true;
            }
            if matches!(ch, '?' | ':') && followed {
                block_indicators = true;
            }
            if ch == '-' && followed {
                block_indicators = true;
            }
        } else {
            if ch == ':' && followed {
                block_indicators = true;
            }
            if ch == '#' && preceded_by_whitespace {
                block_indicators = true;
            }
        }
        if yaml_break(ch) {
            line_breaks = true;
        }
        if ch != '\n' && !(('\u{20}'..='\u{7e}').contains(&ch)) {
            if yaml_unicode_ok(ch) && ch != '\u{feff}' {
                special = true; // allow_unicode is false for PyYAML safe_dump
            } else {
                special = true;
            }
        }
        if ch == ' ' {
            if index == 0 { leading_space = true; }
            if index + 1 == chars.len() { trailing_space = true; }
            if previous_break { break_space = true; }
            previous_space = true;
            previous_break = false;
        } else if yaml_break(ch) {
            if index == 0 { leading_break = true; }
            if index + 1 == chars.len() { trailing_break = true; }
            if previous_space { space_break = true; }
            previous_space = false;
            previous_break = true;
        } else {
            previous_space = false;
            previous_break = false;
        }
        preceded_by_whitespace = yaml_white(ch);
    }
    let mut plain = true;
    let mut single = true;
    if leading_space || leading_break || trailing_space || trailing_break {
        plain = false;
    }
    if break_space {
        plain = false;
        single = false;
    }
    if space_break || special {
        plain = false;
        single = false;
    }
    if line_breaks {
        plain = false;
    }
    if block_indicators {
        plain = false;
    }
    // Resolver: values that look like ints, floats, bools, or null are quoted.
    if plain && !pyyaml_plain_ok(s) {
        plain = false;
    }
    ScalarStyle { plain, single }
}

struct YamlWriter {
    out: String,
    column: usize,
    whitespace: bool,
    indention: bool,
}

impl YamlWriter {
    fn write_indent(&mut self, indent: usize) {
        if !self.indention || self.column > indent || (self.column == indent && !self.whitespace) {
            self.out.push('\n');
            self.whitespace = true;
            self.indention = true;
            self.column = 0;
        }
        if self.column < indent {
            self.whitespace = true;
            self.out.push_str(&" ".repeat(indent - self.column));
            self.column = indent;
        }
    }

    fn write_single(&mut self, text: &str, indent: usize) {
        self.out.push('\'');
        self.column += 1;
        self.whitespace = false;
        let chars: Vec<char> = text.chars().collect();
        let mut spaces = false;
        let mut breaks = false;
        let mut start = 0usize;
        let mut end = 0usize;
        while end <= chars.len() {
            let ch = if end < chars.len() { Some(chars[end]) } else { None };
            if spaces {
                if ch.is_none() || ch != Some(' ') {
                    if start + 1 == end && self.column > 80 && start != 0 && end != chars.len() {
                        self.write_indent(indent);
                    } else {
                        for c in &chars[start..end] {
                            self.out.push(*c);
                            self.column += 1;
                        }
                    }
                    start = end;
                }
            } else if breaks {
                if ch.is_none() || !matches!(ch, Some(c) if yaml_break(c)) {
                    if chars[start] == '\n' {
                        self.out.push('\n');
                        self.column = 0;
                        self.whitespace = true;
                        self.indention = true;
                    }
                    for br in &chars[start..end] {
                        if *br == '\n' {
                            self.out.push('\n');
                        } else {
                            self.out.push(*br);
                        }
                        self.column = 0;
                        self.whitespace = true;
                        self.indention = true;
                    }
                    self.write_indent(indent);
                    start = end;
                }
            } else if ch.is_none() || matches!(ch, Some(' ') | Some('\n') | Some('\u{85}') | Some('\u{2028}') | Some('\u{2029}') | Some('\'')) {
                if start < end {
                    for c in &chars[start..end] {
                        self.out.push(*c);
                        self.column += 1;
                    }
                    start = end;
                }
            }
            if ch == Some('\'') {
                self.out.push_str("''");
                self.column += 2;
                start = end + 1;
            }
            if let Some(c) = ch {
                spaces = c == ' ';
                breaks = yaml_break(c);
            }
            end += 1;
        }
        self.out.push('\'');
        self.column += 1;
    }

    fn escape_double(ch: char) -> String {
        match ch {
            '\0' => "\\0".into(),
            '\u{7}' => "\\a".into(),
            '\u{8}' => "\\b".into(),
            '\t' => "\\t".into(),
            '\n' => "\\n".into(),
            '\u{b}' => "\\v".into(),
            '\u{c}' => "\\f".into(),
            '\r' => "\\r".into(),
            '\u{1b}' => "\\e".into(),
            '"' => "\\\"".into(),
            '\\' => "\\\\".into(),
            '\u{85}' => "\\N".into(),
            '\u{a0}' => "\\_".into(),
            '\u{2028}' => "\\L".into(),
            '\u{2029}' => "\\P".into(),
            c if (c as u32) <= 0xFF => format!("\\x{:02X}", c as u32),
            c if (c as u32) <= 0xFFFF => format!("\\u{:04X}", c as u32),
            c => format!("\\U{:08X}", c as u32),
        }
    }

    fn write_double(&mut self, text: &str, indent: usize) {
        self.out.push('"');
        self.column += 1;
        self.whitespace = false;
        let chars: Vec<char> = text.chars().collect();
        let mut start = 0usize;
        let mut end = 0usize;
        while end <= chars.len() {
            let ch = if end < chars.len() { Some(chars[end]) } else { None };
            let must_escape = match ch {
                None => true,
                Some(c) => matches!(c, '"' | '\\' | '\u{85}' | '\u{2028}' | '\u{2029}' | '\u{feff}')
                    || !('\u{20}'..='\u{7e}').contains(&c),
            };
            if must_escape {
                if start < end {
                    for c in &chars[start..end] {
                        self.out.push(*c);
                        self.column += 1;
                    }
                    start = end;
                }
                if let Some(c) = ch {
                    let esc = Self::escape_double(c);
                    self.column += esc.chars().count();
                    self.out.push_str(&esc);
                    start = end + 1;
                }
            }
            if end > 0 && end + 1 < chars.len() && (ch == Some(' ') || start >= end) && self.column + (end - start) > 80 {
                if start < end {
                    for c in &chars[start..end] {
                        self.out.push(*c);
                    }
                    self.column += end - start;
                    start = end;
                }
                self.out.push('\\');
                self.column += 1;
                self.write_indent(indent);
                self.whitespace = false;
                self.indention = false;
                if chars[start] == ' ' {
                    self.out.push('\\');
                    self.column += 1;
                }
            }
            end += 1;
        }
        self.out.push('"');
    }
}

fn emit_yaml_string(s: &str, column: usize, indent: usize) -> String {
    let mut style = analyze_yaml_scalar(s);
    if s.chars().any(|ch| !('\u{20}'..='\u{7e}').contains(&ch)) {
        style.plain = false;
        style.single = false;
    }
    if style.plain {
        return pyyaml_fold(s, column, indent);
    }
    let mut writer = YamlWriter { out: String::new(), column, whitespace: true, indention: true };
    if style.single {
        writer.write_single(s, indent);
    } else {
        writer.write_double(s, indent);
    }
    writer.out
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
                    Value::Str(s) => {
                        out.push(' ');
                        let column = indent + key.chars().count() + 2;
                        out.push_str(&emit_yaml_string(s, column, indent + 2));
                        out.push('\n');
                    }
                    other => {
                        out.push(' ');
                        let scalar = pyyaml_scalar(other);
                        let column = indent + key.chars().count() + 2;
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
                                Value::Str(s) => {
                                    out.push(' ');
                                    let column = indent + 2 + key.chars().count() + 2;
                                    out.push_str(&emit_yaml_string(s, column, indent + 4));
                                    out.push('\n');
                                }
                                other => {
                                    out.push(' ');
                                    let scalar = pyyaml_scalar(other);
                                    let column = indent + 2 + key.chars().count() + 2;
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
                    Value::Str(s) => {
                        out.push(' ');
                        out.push_str(&emit_yaml_string(s, indent + 2, indent + 2));
                        out.push('\n');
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
