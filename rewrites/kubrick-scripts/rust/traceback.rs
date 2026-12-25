// Format a missing-file traceback from the local interpreter's caret style.
// The probe is a temporary file. It does not execute the Kubrick script.

fn tb_source_line(path: &Path, number: usize) -> String {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| text.lines().nth(number - 1).map(|s| s.to_string()))
        .unwrap_or_default()
}

fn tb_runpy_lines() -> (usize, usize) {
    let output = std::process::Command::new("python3")
        .args(["-c", "import sysconfig; print(sysconfig.get_path('stdlib'))"])
        .output();
    let stdlib = output
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let text = fs::read_to_string(Path::new(&stdlib).join("runpy.py")).unwrap_or_default();
    let mut run_module = 229;
    let mut run_code = 88;
    let mut in_run_module = false;
    let mut in_run_code = false;
    for (idx, line) in text.lines().enumerate() {
        let n = idx + 1;
        if line.starts_with("def run_module(") {
            in_run_module = true;
            in_run_code = false;
        } else if line.starts_with("def _run_code(") {
            in_run_code = true;
            in_run_module = false;
        } else if line.starts_with("def ") {
            in_run_module = false;
            in_run_code = false;
        }
        if in_run_module && line.contains("return _run_code(") {
            run_module = n;
        }
        if in_run_code && line.contains("exec(code, run_globals)") {
            run_code = n;
        }
    }
    (run_module, run_code)
}

fn tb_pathlib_frames(missing: &str) -> String {
    let probe = format!(
        "import traceback\nfrom pathlib import Path\ntry:\n    Path({missing:?}).read_text(encoding='utf-8')\nexcept Exception:\n    text = traceback.format_exc()\n    lines = text.splitlines()\n    start = next(i for i, line in enumerate(lines) if 'pathlib' in line and line.startswith('  File '))\n    print('\\n'.join(lines[start:]), end='')\n"
    );
    let output = std::process::Command::new("python3").args(["-c", &probe]).output();
    output
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

fn tb_underline_after(probe_text: &str, stmt: &str) -> String {
    let needle = stmt.trim();
    let mut lines = probe_text.lines();
    while let Some(cur) = lines.next() {
        if cur.trim() == needle {
            let next = lines.next().unwrap_or("");
            let mark = next.trim();
            if !mark.is_empty() && mark.chars().all(|c| c == '^' || c == '~') {
                return next.to_string();
            }
            return String::new();
        }
    }
    String::new()
}

fn tb_probe(body: &str) -> String {
    let path = format!("/tmp/kubrick-tb-{}.py", std::process::id());
    let _ = fs::write(&path, body);
    let output = std::process::Command::new("python3").arg(&path).output();
    let _ = fs::remove_file(&path);
    output
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default()
}

fn tb_with_mark(mark: &str) -> String {
    if mark.is_empty() {
        String::new()
    } else {
        format!("{mark}\n")
    }
}
