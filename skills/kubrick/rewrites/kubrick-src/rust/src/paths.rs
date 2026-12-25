use std::env;
use std::path::{Path, PathBuf};

pub fn find_skill_root() -> PathBuf {
    if let Ok(v) = env::var("KUBRICK_REWRITE_ROOT") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(exe) = env::current_exe() {
        let mut cur = exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
        for _ in 0..8 {
            if cur.join("SKILL.md").is_file() && cur.join("src/kubrick").is_dir() {
                return cur;
            }
            if !cur.pop() {
                break;
            }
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

pub fn project_root() -> PathBuf {
    if let Ok(v) = env::var("KUBRICK_PROJECT_DIR") {
        let t = v.trim();
        if !t.is_empty() {
            return PathBuf::from(t).canonicalize().unwrap_or_else(|_| PathBuf::from(t));
        }
    }
    env::current_dir()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn kubrick_out_dir(parts: &[&str]) -> PathBuf {
    let mut path = project_root().join("out").join("kubrick");
    for p in parts {
        path.push(p);
    }
    let _ = std::fs::create_dir_all(&path);
    path
}

pub fn write_text(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)
}
