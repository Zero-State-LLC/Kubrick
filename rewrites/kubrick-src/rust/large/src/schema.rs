use crate::jsonutil::python_repr;
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct SchemaError {
    pub path: Vec<PathItem>,
    pub message: String,
    pub validator: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PathItem {
    Key(String),
    Index(i64),
}

pub fn render_path(path: &[PathItem]) -> String {
    let mut parts = String::new();
    for item in path {
        match item {
            PathItem::Index(i) => parts.push_str(&format!("[{}]", i)),
            PathItem::Key(k) => {
                if !parts.is_empty() {
                    parts.push('.');
                }
                parts.push_str(k);
            }
        }
    }
    if parts.is_empty() {
        "$".into()
    } else {
        parts
    }
}

pub fn validate(instance: &Value, schema: &Value, schema_path: &Path) -> Vec<SchemaError> {
    let mut errors = Vec::new();
    let base = schema_path.parent().unwrap_or(Path::new("."));
    iter_errors(instance, schema, schema, base, &mut Vec::new(), &mut errors);
    errors.sort_by(|a, b| a.path.cmp(&b.path));
    errors
}

fn iter_errors(
    instance: &Value,
    schema: &Value,
    root: &Value,
    base: &Path,
    path: &mut Vec<PathItem>,
    errors: &mut Vec<SchemaError>,
) {
    if let Some(b) = schema.as_bool() {
        if !b {
            errors.push(SchemaError {
                path: path.clone(),
                message: format!("False schema does not allow {}", python_repr(instance)),
                validator: "false schema".into(),
            });
        }
        return;
    }
    let Some(obj) = schema.as_object() else {
        return;
    };
    if let Some(r) = obj.get("$ref").and_then(|v| v.as_str()) {
        if let Some((resolved, new_root, new_base)) = resolve_ref(r, root, base) {
            iter_errors(instance, &resolved, &new_root, &new_base, path, errors);
        }
        return;
    }
    if let Some(c) = obj.get("const") {
        if instance != c {
            errors.push(SchemaError {
                path: path.clone(),
                message: format!("{} was expected", python_repr(c)),
                validator: "const".into(),
            });
        }
    }
    if let Some(Value::Array(opts)) = obj.get("enum") {
        if !opts.iter().any(|o| o == instance) {
            errors.push(SchemaError {
                path: path.clone(),
                message: format!("{} is not one of {}", python_repr(instance), python_repr(&Value::Array(opts.clone()))),
                validator: "enum".into(),
            });
        }
    }
    if let Some(addl) = obj.get("additionalProperties") {
        if let Some(map) = instance.as_object() {
            let known: HashSet<&str> = obj
                .get("properties")
                .and_then(|v| v.as_object())
                .map(|p| p.keys().map(|s| s.as_str()).collect())
                .unwrap_or_default();
            let mut extras: Vec<&String> = map.keys().filter(|k| !known.contains(k.as_str())).collect();
            extras.sort();
            if addl.as_bool() == Some(false) && !extras.is_empty() {
                let message = if extras.len() == 1 {
                    format!("Additional properties are not allowed ('{}' was unexpected)", extras[0])
                } else {
                    let listed = extras.iter().map(|s| format!("'{}'", s)).collect::<Vec<_>>().join(", ");
                    format!("Additional properties are not allowed ({} were unexpected)", listed)
                };
                errors.push(SchemaError {
                    path: path.clone(),
                    message,
                    validator: "additionalProperties".into(),
                });
            } else if addl.is_object() || addl.as_bool() == Some(true) {
                if addl.is_object() {
                    for k in extras {
                        path.push(PathItem::Key(k.clone()));
                        iter_errors(&map[k], addl, root, base, path, errors);
                        path.pop();
                    }
                }
            }
        }
    }
    if let Some(props) = obj.get("properties").and_then(|v| v.as_object()) {
        if let Some(map) = instance.as_object() {
            for (k, sub) in props {
                if let Some(val) = map.get(k) {
                    path.push(PathItem::Key(k.clone()));
                    iter_errors(val, sub, root, base, path, errors);
                    path.pop();
                }
            }
        }
    }
    if let Some(Value::Array(req)) = obj.get("required") {
        if let Some(map) = instance.as_object() {
            for item in req {
                if let Some(key) = item.as_str() {
                    if !map.contains_key(key) {
                        errors.push(SchemaError {
                            path: path.clone(),
                            message: format!("'{}' is a required property", key),
                            validator: "required".into(),
                        });
                    }
                }
            }
        }
    }
    if let Some(t) = obj.get("type") {
        if !type_ok(instance, t) {
            errors.push(SchemaError {
                path: path.clone(),
                message: format!("{} is not of type {}", python_repr(instance), type_name(t)),
                validator: "type".into(),
            });
        }
    }
    if let Some(items) = obj.get("items") {
        if let Some(arr) = instance.as_array() {
            for (i, val) in arr.iter().enumerate() {
                path.push(PathItem::Index(i as i64));
                iter_errors(val, items, root, base, path, errors);
                path.pop();
            }
        }
    }
    if let Some(n) = obj.get("minItems").and_then(|v| v.as_u64()) {
        if let Some(arr) = instance.as_array() {
            if (arr.len() as u64) < n {
                let msg = if n == 1 {
                    format!("{} should be non-empty", python_repr(instance))
                } else {
                    format!("{} is too short", python_repr(instance))
                };
                errors.push(SchemaError {
                    path: path.clone(),
                    message: msg,
                    validator: "minItems".into(),
                });
            }
        }
    }
    if let Some(n) = obj.get("maxItems").and_then(|v| v.as_u64()) {
        if let Some(arr) = instance.as_array() {
            if (arr.len() as u64) > n {
                errors.push(SchemaError {
                    path: path.clone(),
                    message: format!("{} is too long", python_repr(instance)),
                    validator: "maxItems".into(),
                });
            }
        }
    }
    if obj.get("uniqueItems").and_then(|v| v.as_bool()) == Some(true) {
        if let Some(arr) = instance.as_array() {
            let mut seen = Vec::new();
            let mut dup = false;
            for item in arr {
                if seen.iter().any(|s| s == item) {
                    dup = true;
                    break;
                }
                seen.push(item.clone());
            }
            if dup {
                errors.push(SchemaError {
                    path: path.clone(),
                    message: format!("{} has non-unique elements", python_repr(instance)),
                    validator: "uniqueItems".into(),
                });
            }
        }
    }
    if let Some(n) = obj.get("minLength").and_then(|v| v.as_u64()) {
        if let Some(s) = instance.as_str() {
            if (s.chars().count() as u64) < n {
                errors.push(SchemaError {
                    path: path.clone(),
                    message: format!("{} is too short", python_repr(instance)),
                    validator: "minLength".into(),
                });
            }
        }
    }
    if let Some(n) = obj.get("maxLength").and_then(|v| v.as_u64()) {
        if let Some(s) = instance.as_str() {
            if (s.chars().count() as u64) > n {
                errors.push(SchemaError {
                    path: path.clone(),
                    message: format!("{} is too long", python_repr(instance)),
                    validator: "maxLength".into(),
                });
            }
        }
    }
    if let Some(pat) = obj.get("pattern").and_then(|v| v.as_str()) {
        if let Some(s) = instance.as_str() {
            if let Ok(re) = Regex::new(pat) {
                if !re.is_match(s) {
                    errors.push(SchemaError {
                        path: path.clone(),
                        message: format!("{} does not match '{}'", python_repr(instance), pat),
                        validator: "pattern".into(),
                    });
                }
            }
        }
    }
    if let Some(min) = obj.get("minimum").and_then(json_f64) {
        if let Some(v) = json_f64(instance) {
            if v < min {
                errors.push(SchemaError {
                    path: path.clone(),
                    message: format!("{} is less than the minimum of {}", python_repr(instance), trim_num(min)),
                    validator: "minimum".into(),
                });
            }
        }
    }
    if let Some(max) = obj.get("maximum").and_then(json_f64) {
        if let Some(v) = json_f64(instance) {
            if v > max {
                errors.push(SchemaError {
                    path: path.clone(),
                    message: format!("{} is greater than the maximum of {}", python_repr(instance), trim_num(max)),
                    validator: "maximum".into(),
                });
            }
        }
    }
    if let Some(min) = obj.get("exclusiveMinimum").and_then(json_f64) {
        if let Some(v) = json_f64(instance) {
            if v <= min {
                errors.push(SchemaError {
                    path: path.clone(),
                    message: format!(
                        "{} is less than or equal to the minimum of {}",
                        python_repr(instance),
                        trim_num(min)
                    ),
                    validator: "exclusiveMinimum".into(),
                });
            }
        }
    }
    if let Some(Value::Array(subs)) = obj.get("allOf") {
        for sub in subs {
            iter_errors(instance, sub, root, base, path, errors);
        }
    }
    if let Some(Value::Array(subs)) = obj.get("oneOf") {
        let mut matched = 0;
        for sub in subs {
            let mut tmp = Vec::new();
            iter_errors(instance, sub, root, base, &mut path.clone(), &mut tmp);
            if tmp.is_empty() {
                matched += 1;
            }
        }
        if matched != 1 {
            errors.push(SchemaError {
                path: path.clone(),
                message: format!("{} is not valid under any of the given schemas", python_repr(instance)),
                validator: "oneOf".into(),
            });
        }
    }
    if let Some(cond) = obj.get("if") {
        let mut tmp = Vec::new();
        iter_errors(instance, cond, root, base, &mut path.clone(), &mut tmp);
        if tmp.is_empty() {
            if let Some(then) = obj.get("then") {
                iter_errors(instance, then, root, base, path, errors);
            }
        }
    }
}

fn resolve_ref(r: &str, root: &Value, base: &Path) -> Option<(Value, Value, PathBuf)> {
    if let Some(frag) = r.strip_prefix("#/") {
        let mut cur = root;
        for part in frag.split('/') {
            cur = cur.get(part)?;
        }
        return Some((cur.clone(), root.clone(), base.to_path_buf()));
    }
    if r.starts_with('#') {
        return Some((root.clone(), root.clone(), base.to_path_buf()));
    }
    let path = base.join(r);
    let text = std::fs::read_to_string(&path).ok()?;
    let loaded: Value = if path.extension().and_then(|s| s.to_str()) == Some("json") {
        serde_json::from_str(&text).ok()?
    } else {
        crate::yamlload::yaml_to_json(&text).ok()?
    };
    Some((loaded.clone(), loaded, path.parent().unwrap_or(base).to_path_buf()))
}

fn type_ok(instance: &Value, t: &Value) -> bool {
    match t {
        Value::String(s) => type_one(instance, s),
        Value::Array(items) => items.iter().any(|x| x.as_str().map(|s| type_one(instance, s)).unwrap_or(false)),
        _ => true,
    }
}

fn type_one(instance: &Value, t: &str) -> bool {
    match t {
        "object" => instance.is_object(),
        "array" => instance.is_array(),
        "string" => instance.is_string(),
        "boolean" => instance.is_boolean(),
        "null" => instance.is_null(),
        "integer" => instance.as_i64().is_some() || instance.as_u64().is_some() || instance.as_f64().map(|f| f.fract() == 0.0 && instance.is_number() && !instance.is_f64_only()).unwrap_or(false) || matches!(instance, Value::Number(n) if n.is_i64() || n.is_u64()),
        "number" => instance.is_number(),
        _ => true,
    }
}

trait F64Only {
    fn is_f64_only(&self) -> bool;
}
impl F64Only for Value {
    fn is_f64_only(&self) -> bool {
        matches!(self, Value::Number(n) if n.as_f64().is_some() && n.as_i64().is_none() && n.as_u64().is_none())
    }
}

fn type_name(t: &Value) -> String {
    match t {
        Value::String(s) => format!("'{}'", s),
        Value::Array(items) => items
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| format!("'{}'", s))
            .collect::<Vec<_>>()
            .join(", "),
        _ => python_repr(t),
    }
}

fn json_f64(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)).or_else(|| v.as_u64().map(|u| u as f64))
}

fn trim_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{}", v)
    }
}
