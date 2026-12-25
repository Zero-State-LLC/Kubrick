// Draft 2020-12 subset used by repository schemas.
// Keywords: $ref, $defs, type, required, properties, additionalProperties,
// items, enum, const, min/max length and items, uniqueItems, pattern,
// minimum, maximum, exclusiveMinimum, allOf, oneOf, if/then.
// format is recorded and not asserted, matching Draft202012Validator defaults.

fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => {
            if n.fract() == 0.0 && n.is_finite() {
                format!("{n:.1}")
            } else {
                format!("{n}")
            }
        }
        Value::Str(s) => py_repr_str(s),
        Value::List(items) => {
            let inner: Vec<String> = items.iter().map(py_repr).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Map(items) => {
            let inner: Vec<String> = items
                .iter()
                .map(|(k, val)| format!("{}: {}", py_repr_str(k), py_repr(val)))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
    }
}

fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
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
            c if (c as u32) < 32 => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

#[derive(Clone)]
struct SchemaError {
    path: Vec<PathPart>,
    message: String,
    validator: String,
}

#[derive(Clone, Debug)]
enum PathPart {
    Key(String),
    Index(i64),
}

fn path_cmp(a: &PathPart, b: &PathPart) -> std::cmp::Ordering {
    match (a, b) {
        (PathPart::Index(x), PathPart::Index(y)) => x.cmp(y),
        (PathPart::Key(x), PathPart::Key(y)) => x.cmp(y),
        (PathPart::Index(_), PathPart::Key(_)) => std::cmp::Ordering::Less,
        (PathPart::Key(_), PathPart::Index(_)) => std::cmp::Ordering::Greater,
    }
}

fn render_path(path: &[PathPart]) -> String {
    if path.is_empty() {
        return "$".into();
    }
    let mut out = String::new();
    for part in path {
        match part {
            PathPart::Index(n) => out.push_str(&format!("[{n}]")),
            PathPart::Key(k) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(k);
            }
        }
    }
    out
}

fn type_name_ok(instance: &Value, name: &str) -> bool {
    match name {
        "null" => matches!(instance, Value::Null),
        "boolean" => matches!(instance, Value::Bool(_)),
        "integer" => match instance {
            Value::Int(_) => true,
            Value::Float(n) => n.fract() == 0.0 && n.is_finite(),
            _ => false,
        },
        "number" => matches!(instance, Value::Int(_) | Value::Float(_)),
        "string" => matches!(instance, Value::Str(_)),
        "array" => matches!(instance, Value::List(_)),
        "object" => matches!(instance, Value::Map(_)),
        _ => true,
    }
}

fn type_ok(instance: &Value, spec: &Value) -> bool {
    match spec {
        Value::Str(name) => type_name_ok(instance, name),
        Value::List(names) => names.iter().any(|n| n.as_str().map(|s| type_name_ok(instance, s)).unwrap_or(false)),
        _ => true,
    }
}

fn type_label(spec: &Value) -> String {
    match spec {
        Value::Str(name) => format!("'{name}'"),
        Value::List(names) => names
            .iter()
            .filter_map(|n| n.as_str().map(|s| format!("'{s}'")))
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Int(n) => Some(*n as f64),
        Value::Float(n) => Some(*n),
        _ => None,
    }
}

fn schema_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Float(y)) | (Value::Float(y), Value::Int(x)) => (*x as f64) == *y,
        _ => a == b,
    }
}

fn pattern_ok(pattern: &str, text: &str) -> bool {
    match pattern {
        r"^3\.[0-9]{1,2}$" => {
            text.starts_with("3.")
                && (1..=2).contains(&text[2..].len())
                && text[2..].chars().all(|c| c.is_ascii_digit())
        }
        r"^[0-9]+\.[0-9]+\.[0-9]+$" => {
            let parts: Vec<&str> = text.split('.').collect();
            parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        }
        r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$" => {
            let b = text.as_bytes();
            b.len() == 10
                && b[4] == b'-'
                && b[7] == b'-'
                && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        }
        r"^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$" => {
            let b = text.as_bytes();
            b.len() == 36
                && b[8] == b'-'
                && b[13] == b'-'
                && b[18] == b'-'
                && b[23] == b'-'
                && b[14] == b'4'
                && matches!(b[19], b'8' | b'9' | b'a' | b'b')
                && b.iter().enumerate().all(|(i, c)| {
                    matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_digit() || (b'a'..=b'f').contains(c)
                })
        }
        r"^[A-Z0-9_]{1,48}$" => {
            (1..=48).contains(&text.len())
                && text.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        }
        r"^[A-Z][A-Z0-9_]*$" => {
            let mut chars = text.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_uppercase())
                && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        }
        r"^[a-z0-9][a-z0-9_-]*$" => {
            let mut chars = text.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        }
        r"^[a-z0-9_]{1,96}$" => {
            (1..=96).contains(&text.len())
                && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        }
        r"^[a-z][a-z0-9_-]{0,31}$" => {
            let mut chars = text.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
                && text.len() <= 32
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        }
        _ => false,
    }
}

fn resolve_ref<'a>(
    root: &'a Value,
    reference: &str,
    schema_dir: &Path,
    loaded: &'a mut Vec<(String, Value)>,
) -> Option<&'a Value> {
    if let Some(rest) = reference.strip_prefix("#/") {
        let mut current = root;
        for part in rest.split('/') {
            current = current.get(part)?;
        }
        return Some(current);
    }
    if reference.contains("://") || reference.starts_with('#') {
        return None;
    }
    let path = schema_dir.join(reference);
    let key = path.to_string_lossy().to_string();
    if !loaded.iter().any(|(k, _)| k == &key) {
        let text = fs::read_to_string(&path).ok()?;
        let value = if key.to_ascii_lowercase().ends_with(".json") {
            parse_json(&text).ok()?
        } else {
            parse_yaml(&text).ok()?
        };
        loaded.push((key.clone(), value));
    }
    loaded.iter().find(|(k, _)| k == &key).map(|(_, v)| v)
}

fn validate_schema(
    instance: &Value,
    schema: &Value,
    root: &Value,
    schema_dir: &Path,
    loaded: &mut Vec<(String, Value)>,
    path: &mut Vec<PathPart>,
    errors: &mut Vec<SchemaError>,
) {
    let Some(map) = schema.as_map() else { return };
    // jsonschema reports errors in the order the keywords appear in the schema.
    for (keyword, _) in map {
        match keyword.as_str() {
            "$ref" => {
                if let Some(Value::Str(reference)) = schema.get("$ref") {
                    if let Some(target) = resolve_ref(root, reference, schema_dir, loaded) {
                        let target = target.clone();
                        let next_root = if reference.starts_with("#/") { root.clone() } else { target.clone() };
                        let next_dir = if reference.starts_with("#/") {
                            schema_dir.to_path_buf()
                        } else {
                            schema_dir.join(reference).parent().unwrap_or(schema_dir).to_path_buf()
                        };
                        validate_schema(instance, &target, &next_root, &next_dir, loaded, path, errors);
                    }
                }
            }
            "type" => {
                if let Some(spec) = schema.get("type") {
                    if !type_ok(instance, spec) {
                        errors.push(SchemaError {
                            path: path.clone(),
                            message: format!("{} is not of type {}", py_repr(instance), type_label(spec)),
                            validator: "type".into(),
                        });
                    }
                }
            }
            "required" => {
                if let Some(Value::List(required)) = schema.get("required") {
                    if let Value::Map(_) = instance {
                        for item in required {
                            if let Some(name) = item.as_str() {
                                if instance.get(name).is_none() {
                                    errors.push(SchemaError {
                                        path: path.clone(),
                                        message: format!("'{name}' is a required property"),
                                        validator: "required".into(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            "properties" => {
                if let Some(Value::Map(props)) = schema.get("properties") {
                    if let Value::Map(_) = instance {
                        for (name, sub) in props {
                            if let Some(child) = instance.get(name) {
                                path.push(PathPart::Key(name.clone()));
                                validate_schema(child, sub, root, schema_dir, loaded, path, errors);
                                path.pop();
                            }
                        }
                    }
                }
            }
            "additionalProperties" => {
                if let Some(extra) = schema.get("additionalProperties") {
                    if let Value::Map(items) = instance {
                        let known: Vec<String> = schema
                            .get("properties")
                            .and_then(|v| v.as_map())
                            .map(|m| m.iter().map(|(k, _)| k.clone()).collect())
                            .unwrap_or_default();
                        let mut unexpected: Vec<String> = items
                            .iter()
                            .map(|(k, _)| k.clone())
                            .filter(|k| !known.iter().any(|n| n == k))
                            .collect();
                        unexpected.sort();
                        match extra {
                            Value::Bool(false) if !unexpected.is_empty() => {
                                let shown = if unexpected.len() == 1 {
                                    format!("'{}' was unexpected", unexpected[0])
                                } else {
                                    let names = unexpected.iter().map(|n| format!("'{n}'")).collect::<Vec<_>>().join(", ");
                                    format!("{names} were unexpected")
                                };
                                errors.push(SchemaError {
                                    path: path.clone(),
                                    message: format!("Additional properties are not allowed ({shown})"),
                                    validator: "additionalProperties".into(),
                                });
                            }
                            Value::Map(_) => {
                                for name in unexpected {
                                    if let Some(child) = instance.get(&name) {
                                        path.push(PathPart::Key(name));
                                        validate_schema(child, extra, root, schema_dir, loaded, path, errors);
                                        path.pop();
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            "items" => {
                if let Some(items_schema) = schema.get("items") {
                    if let Value::List(items) = instance {
                        for (idx, child) in items.iter().enumerate() {
                            path.push(PathPart::Index(idx as i64));
                            validate_schema(child, items_schema, root, schema_dir, loaded, path, errors);
                            path.pop();
                        }
                    }
                }
            }
            "enum" => {
                if let Some(Value::List(options)) = schema.get("enum") {
                    if !options.iter().any(|opt| schema_equal(opt, instance)) {
                        let shown = options.iter().map(py_repr).collect::<Vec<_>>().join(", ");
                        errors.push(SchemaError {
                            path: path.clone(),
                            message: format!("{} is not one of [{shown}]", py_repr(instance)),
                            validator: "enum".into(),
                        });
                    }
                }
            }
            "const" => {
                if let Some(expected) = schema.get("const") {
                    if !schema_equal(expected, instance) {
                        errors.push(SchemaError {
                            path: path.clone(),
                            message: format!("{} was expected", py_repr(expected)),
                            validator: "const".into(),
                        });
                    }
                }
            }
            "minLength" | "maxLength" | "pattern" => {
                if let Value::Str(text) = instance {
                    let len = text.chars().count() as i64;
                    if keyword == "minLength" {
                        if let Some(Value::Int(min)) = schema.get("minLength") {
                            if len < *min {
                                errors.push(SchemaError {
                                    path: path.clone(),
                                    message: format!("{} is too short", py_repr(instance)),
                                    validator: "minLength".into(),
                                });
                            }
                        }
                    } else if keyword == "maxLength" {
                        if let Some(Value::Int(max)) = schema.get("maxLength") {
                            if len > *max {
                                errors.push(SchemaError {
                                    path: path.clone(),
                                    message: format!("{} is too long", py_repr(instance)),
                                    validator: "maxLength".into(),
                                });
                            }
                        }
                    } else if let Some(Value::Str(pattern)) = schema.get("pattern") {
                        if !pattern_ok(pattern, text) {
                            errors.push(SchemaError {
                                path: path.clone(),
                                message: format!("{} does not match '{pattern}'", py_repr(instance)),
                                validator: "pattern".into(),
                            });
                        }
                    }
                }
            }
            "minItems" | "maxItems" | "uniqueItems" => {
                if let Value::List(items) = instance {
                    let len = items.len() as i64;
                    if keyword == "minItems" {
                        if let Some(Value::Int(min)) = schema.get("minItems") {
                            if len < *min {
                                errors.push(SchemaError {
                                    path: path.clone(),
                                    message: format!("{} is too short", py_repr(instance)),
                                    validator: "minItems".into(),
                                });
                            }
                        }
                    } else if keyword == "maxItems" {
                        if let Some(Value::Int(max)) = schema.get("maxItems") {
                            if len > *max {
                                errors.push(SchemaError {
                                    path: path.clone(),
                                    message: format!("{} is too long", py_repr(instance)),
                                    validator: "maxItems".into(),
                                });
                            }
                        }
                    } else if matches!(schema.get("uniqueItems"), Some(Value::Bool(true))) {
                        let mut seen = Vec::new();
                        let mut dup = false;
                        for item in items {
                            if seen.iter().any(|prev| schema_equal(prev, item)) {
                                dup = true;
                                break;
                            }
                            seen.push(item.clone());
                        }
                        if dup {
                            errors.push(SchemaError {
                                path: path.clone(),
                                message: format!("{} has non-unique elements", py_repr(instance)),
                                validator: "uniqueItems".into(),
                            });
                        }
                    }
                }
            }
            "minimum" | "maximum" | "exclusiveMinimum" => {
                if let Some(number) = as_f64(instance) {
                    if keyword == "minimum" {
                        if let Some(min) = schema.get("minimum").and_then(as_f64) {
                            if number < min {
                                errors.push(SchemaError {
                                    path: path.clone(),
                                    message: format!("{} is less than the minimum of {}", py_repr(instance), py_repr(schema.get("minimum").unwrap())),
                                    validator: "minimum".into(),
                                });
                            }
                        }
                    } else if keyword == "maximum" {
                        if let Some(max) = schema.get("maximum").and_then(as_f64) {
                            if number > max {
                                errors.push(SchemaError {
                                    path: path.clone(),
                                    message: format!("{} is greater than the maximum of {}", py_repr(instance), py_repr(schema.get("maximum").unwrap())),
                                    validator: "maximum".into(),
                                });
                            }
                        }
                    } else if let Some(min) = schema.get("exclusiveMinimum").and_then(as_f64) {
                        if number <= min {
                            errors.push(SchemaError {
                                path: path.clone(),
                                message: format!("{} is less than or equal to the minimum of {}", py_repr(instance), py_repr(schema.get("exclusiveMinimum").unwrap())),
                                validator: "exclusiveMinimum".into(),
                            });
                        }
                    }
                }
            }
            "allOf" => {
                if let Some(Value::List(subs)) = schema.get("allOf") {
                    for sub in subs {
                        validate_schema(instance, sub, root, schema_dir, loaded, path, errors);
                    }
                }
            }
            "oneOf" => {
                if let Some(Value::List(subs)) = schema.get("oneOf") {
                    let mut matched = Vec::new();
                    for sub in subs {
                        let mut local = Vec::new();
                        validate_schema(instance, sub, root, schema_dir, loaded, &mut path.clone(), &mut local);
                        if local.is_empty() {
                            matched.push(sub);
                        }
                    }
                    if matched.is_empty() {
                        errors.push(SchemaError {
                            path: path.clone(),
                            message: format!("{} is not valid under any of the given schemas", py_repr(instance)),
                            validator: "oneOf".into(),
                        });
                    } else if matched.len() > 1 {
                        let shown = matched.iter().map(|schema| py_schema_repr(schema)).collect::<Vec<_>>().join(", ");
                        errors.push(SchemaError {
                            path: path.clone(),
                            message: format!("{} is valid under each of {shown}", py_repr(instance)),
                            validator: "oneOf".into(),
                        });
                    }
                }
            }
            "if" => {
                if let Some(cond) = schema.get("if") {
                    let mut local = Vec::new();
                    validate_schema(instance, cond, root, schema_dir, loaded, &mut path.clone(), &mut local);
                    if local.is_empty() {
                        if let Some(then) = schema.get("then") {
                            validate_schema(instance, then, root, schema_dir, loaded, path, errors);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn py_schema_repr(schema: &Value) -> String {
    // jsonschema prints the subschema with Python dict repr, insertion order.
    py_repr(schema)
}

fn iter_errors(instance: &Value, schema: &Value, schema_path: &Path) -> Vec<SchemaError> {
    let mut errors = Vec::new();
    let mut loaded = Vec::new();
    let dir = schema_path.parent().unwrap_or(Path::new("."));
    validate_schema(instance, schema, schema, dir, &mut loaded, &mut Vec::new(), &mut errors);
    errors.sort_by(|a, b| {
        let n = a.path.len().min(b.path.len());
        for i in 0..n {
            let ord = path_cmp(&a.path[i], &b.path[i]);
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        a.path.len().cmp(&b.path.len())
    });
    errors
}
