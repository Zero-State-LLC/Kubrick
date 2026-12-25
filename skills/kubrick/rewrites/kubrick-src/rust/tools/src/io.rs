use crate::json;
use crate::value::Value;
use crate::yaml;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_BYTES: u64 = 2_000_000;

pub fn skill_root() -> PathBuf {
    if let Ok(p) = std::env::var("KUBRICK_SKILL_ROOT") {
        return PathBuf::from(p);
    }
    let mut dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    for _ in 0..8 {
        if dir.join("kubrick.manifest.yaml").is_file() || dir.join("SKILL.md").is_file() {
            return dir;
        }
        if !dir.pop() {
            break;
        }
    }
    PathBuf::from("/tmp/wt-tools")
}

pub fn read_text(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| e.to_string())
}

pub fn write_text(path: &str, text: &str) -> Result<(), String> {
    let p = Path::new(path);
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(p, text).map_err(|e| e.to_string())
}

pub fn load_structured(path: &str) -> Result<Value, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_BYTES {
        return Err(format!(
            "intake exceeds max_bytes ({} > {}): {}",
            meta.len(),
            MAX_BYTES,
            path
        ));
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".json") {
        let v = json::parse(&text)?;
        return Ok(if v.is_null() { Value::object() } else { v });
    }
    let v = yaml::load(&text)?;
    Ok(if v.is_null() { Value::object() } else { v })
}

pub fn load_mapping(path: &str) -> Result<Value, String> {
    let v = load_structured(path)?;
    if !v.truthy() {
        return Ok(Value::object());
    }
    if !v.is_object() {
        return Err(format!("{} must contain a mapping", path));
    }
    Ok(v)
}

pub fn write_structured(path: &str, data: &Value) -> Result<(), String> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".json") {
        write_text(path, &(json::dumps_indent2_unicode(data) + "\n"))
    } else {
        write_text(path, &crate::video_prep::anchor_gate_text(&yaml::dump(data)))
    }
}

pub fn file_exists(path: &str) -> bool {
    Path::new(path).exists()
}

pub fn is_file(path: &str) -> bool {
    Path::new(path).is_file()
}

pub fn is_dir(path: &str) -> bool {
    Path::new(path).is_dir()
}

pub fn resolve(path: &str) -> PathBuf {
    let p = PathBuf::from(path);
    if p.is_absolute() {
        p
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(p)
    }
    .canonicalize()
    .unwrap_or_else(|_| PathBuf::from(path))
}

pub fn parent_dir(path: &str) -> String {
    Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}
