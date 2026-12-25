use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    pub fn object() -> Self {
        Value::Object(Vec::new())
    }
    pub fn array() -> Self {
        Value::Array(Vec::new())
    }
    pub fn str(s: impl Into<String>) -> Self {
        Value::Str(s.into())
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
    pub fn is_object(&self) -> bool {
        matches!(self, Value::Object(_))
    }
    pub fn is_array(&self) -> bool {
        matches!(self, Value::Array(_))
    }
    pub fn is_str(&self) -> bool {
        matches!(self, Value::Str(_))
    }
    pub fn is_bool(&self) -> bool {
        matches!(self, Value::Bool(_))
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(n) => Some(*n as f64),
            Value::Float(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Value>> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }
    pub fn as_object_mut(&mut self) -> Option<&mut Vec<(String, Value)>> {
        match self {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_object()?.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.as_object_mut()?.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
    pub fn set(&mut self, key: &str, val: Value) {
        if let Value::Object(items) = self {
            if let Some((_, slot)) = items.iter_mut().find(|(k, _)| k == key) {
                *slot = val;
            } else {
                items.push((key.to_string(), val));
            }
        }
    }
    pub fn remove(&mut self, key: &str) {
        if let Value::Object(items) = self {
            items.retain(|(k, _)| k != key);
        }
    }
    pub fn push(&mut self, val: Value) {
        if let Value::Array(items) = self {
            items.push(val);
        }
    }
    pub fn keys(&self) -> Vec<String> {
        self.as_object()
            .map(|o| o.iter().map(|(k, _)| k.clone()).collect())
            .unwrap_or_default()
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Int(n) => *n != 0,
            Value::Float(n) => *n != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
        }
    }
    pub fn py_str(&self) -> String {
        match self {
            Value::Null => "None".into(),
            Value::Bool(true) => "True".into(),
            Value::Bool(false) => "False".into(),
            Value::Int(n) => n.to_string(),
            Value::Float(n) => py_float(*n),
            Value::Str(s) => s.clone(),
            other => crate::json::dumps(other, 0, false, true, false),
        }
    }
}

pub fn obj(pairs: Vec<(&str, Value)>) -> Value {
    Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

pub fn py_float(n: f64) -> String {
    if n.is_nan() {
        return "nan".into();
    }
    if n.is_infinite() {
        return if n.is_sign_negative() { "-inf".into() } else { "inf".into() };
    }
    if n == 0.0 {
        return if n.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    let mut s = format!("{}", n);
    if !s.contains('.') && !s.contains('e') && !s.contains('E') {
        s.push_str(".0");
    }
    s
}

pub fn json_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{:.1}", n)
    } else {
        let s = format!("{}", n);
        s
    }
}

pub fn as_list(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => Vec::new(),
        Some(other) => vec![other.clone()],
    }
}

pub fn mapping_or_empty(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Object(_)) => v.unwrap().clone(),
        _ => Value::object(),
    }
}

pub fn as_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Str(s)) => s.trim().to_string(),
        _ => String::new(),
    }
}

pub fn as_number(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        _ => None,
    }
}

pub fn as_float_loose(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Bool(_)) | None | Some(Value::Null) => None,
        Some(Value::Int(n)) => Some(*n as f64),
        Some(Value::Float(n)) => Some(*n),
        Some(Value::Str(s)) => s.parse().ok(),
        _ => None,
    }
}

pub fn string_keyed(v: &Value) -> Option<Value> {
    match v {
        Value::Object(items) => Some(Value::Object(items.clone())),
        _ => None,
    }
}

pub fn rows_of(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(items)) => items.iter().filter(|x| x.is_object()).cloned().collect(),
        _ => Vec::new(),
    }
}

pub fn sorted_map(v: &Value) -> Value {
    match v {
        Value::Object(items) => {
            let mut copy = items.clone();
            copy.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(
                copy.into_iter()
                    .map(|(k, val)| (k, sorted_map(&val)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted_map).collect()),
        other => other.clone(),
    }
}

pub fn btree_from_object(v: &Value) -> BTreeMap<String, Value> {
    let mut m = BTreeMap::new();
    if let Some(items) = v.as_object() {
        for (k, val) in items {
            m.insert(k.clone(), val.clone());
        }
    }
    m
}
