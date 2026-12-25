use serde_json::{Map, Number, Value};
use std::fs;
use std::path::Path;

pub fn load_mapping_path(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    load_mapping(&text, path)
}

pub fn load_mapping(text: &str, path: &Path) -> Result<Value, String> {
    let suffix = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let value = if suffix == "json" {
        serde_json::from_str::<Value>(text).map_err(|e| e.to_string())?
    } else {
        yaml_to_json(text)?
    };
    if value.is_null() {
        return Ok(Value::Object(Map::new()));
    }
    if !value.is_object() {
        return Err(format!("{} must contain a mapping", path.display()));
    }
    Ok(value)
}

pub fn load_structured(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let suffix = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let value = if suffix == "json" {
        serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())?
    } else {
        yaml_to_json(&text)?
    };
    if value.is_null() {
        Ok(Value::Object(Map::new()))
    } else {
        Ok(value)
    }
}

pub fn yaml_to_json(text: &str) -> Result<Value, String> {
    let y: serde_yaml::Value = serde_yaml::from_str(text).map_err(|e| e.to_string())?;
    Ok(yaml_value_to_json(y))
}

fn yaml_value_to_json(v: serde_yaml::Value) -> Value {
    match v {
        serde_yaml::Value::Null => Value::Null,
        serde_yaml::Value::Bool(b) => Value::Bool(b),
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Number(i.into())
            } else if let Some(u) = n.as_u64() {
                Value::Number(u.into())
            } else if let Some(f) = n.as_f64() {
                Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        serde_yaml::Value::String(s) => Value::String(s),
        serde_yaml::Value::Sequence(items) => {
            Value::Array(items.into_iter().map(yaml_value_to_json).collect())
        }
        serde_yaml::Value::Mapping(map) => {
            let mut out = Map::new();
            for (k, val) in map {
                let key = match k {
                    serde_yaml::Value::String(s) => s,
                    other => format!("{}", yaml_key_string(&other)),
                };
                out.insert(key, yaml_value_to_json(val));
            }
            Value::Object(out)
        }
        serde_yaml::Value::Tagged(t) => yaml_value_to_json(t.value),
    }
}

fn yaml_key_string(v: &serde_yaml::Value) -> String {
    match v {
        serde_yaml::Value::String(s) => s.clone(),
        serde_yaml::Value::Bool(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        serde_yaml::Value::Number(n) => n.to_string(),
        serde_yaml::Value::Null => "null".into(),
        _ => format!("{:?}", v),
    }
}
