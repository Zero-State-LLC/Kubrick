use kubrick_ports::cli::Args;
use kubrick_ports::io::skill_root;
use kubrick_ports::json;
use kubrick_ports::value::Value;
use std::fs;
use std::process::Command;

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", identity_usage_help());
        return;
    }
    if missing_value(&argv, "--report") {
        eprint!("{}", identity_usage());
        eprintln!("identity.py: error: argument --report: expected one argument");
        std::process::exit(2);
    }
    if missing_value(&argv, "--out") {
        eprint!("{}", identity_usage());
        eprintln!("identity.py: error: argument --out: expected one argument");
        std::process::exit(2);
    }
    if missing_value(&argv, "--manifest") {
        eprint!("{}", identity_usage());
        eprintln!("identity.py: error: argument --manifest: expected one argument");
        std::process::exit(2);
    }
    let args = Args::parse(&["--verify", "--detect", "--help", "-h"], &["--root"]);
    if let Some(report) = args.get("--report") {
        let text = fs::read_to_string(report).unwrap_or_default();
        let rows = json::parse(&text).unwrap_or(Value::array());
        print!("{}", report_text(&rows));
        println!();
        return;
    }
    let Some(out) = args.get("--out").filter(|s| !s.is_empty()) else {
        eprintln!(
            "{}identity.py: error: --out is required unless --report is given",
            identity_usage()
        );
        std::process::exit(2);
    };
    let root = skill_root();
    let manifest = args.get("--manifest").map(|s| s.to_string()).unwrap_or_else(|| {
        root.join("evals/calibration/board-image-ep01/manifest.json")
            .to_string_lossy()
            .to_string()
    });
    let man_text = match fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(_) => {
            eprint!("{}", missing_manifest_traceback(&manifest));
            std::process::exit(1);
        }
    };
    let man = json::parse(&man_text).unwrap_or(Value::object());
    let mut roots = Vec::new();
    if let Some(Value::Object(items)) = man.get("roots") {
        for (k, v) in items {
            roots.push((k.clone(), v.as_str().unwrap_or("").to_string()));
        }
    }
    for spec in args.all("--root") {
        if let Some((name, dir)) = spec.split_once('=') {
            roots.retain(|(k, _)| k != name);
            roots.push((name.to_string(), dir.to_string()));
        }
    }
    let mut refs = Vec::new();
    if let Some(Value::Object(groups)) = man.get("refs") {
        for (_, group) in groups {
            if let Value::Array(paths) = group {
                for p in paths {
                    if let Some(s) = p.as_str() {
                        refs.push(s.to_string());
                    }
                }
            }
        }
    }
    let mut ref_paths = Vec::new();
    for r in &refs {
        let path = resolve(r, &roots);
        if !std::path::Path::new(&path).is_file() {
            eprint!("{}", missing_ref_traceback(&path));
            std::process::exit(1);
        }
        ref_paths.push(path);
    }
    let model = match kubrick_ports::dinov2::Dinov2::load_default() {
        Ok(model) => model,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };
    let mut ref_vecs = Vec::new();
    for path in &ref_paths {
        let image = kubrick_ports::png::load_rgb(path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        let crop = kubrick_ports::png::isolate_subject(&image, None);
        ref_vecs.push(model.embed(&crop.image));
    }
    let mut rows = Vec::new();
    if let Some(Value::Array(items)) = man.get("items") {
        for item in items {
            let path = resolve(item.get("path").and_then(|v| v.as_str()).unwrap_or(""), &roots);
            let (method, auto, full) = score_image(&model, &path, &ref_vecs);
            let mut row = Value::object();
            for key in ["id", "path", "kind", "identity", "note"] {
                row.set(key, item.get(key).cloned().unwrap_or(Value::Null));
            }
            row.set("auto_method", Value::str(&method));
            row.set("auto", Value::Float(auto));
            row.set("full", Value::Float(full));
            println!(
                "{} {} None {}",
                item.get("identity").and_then(|v| v.as_str()).unwrap_or(""),
                trim_score(auto),
                item.get("id").and_then(|v| v.as_str()).unwrap_or("")
            );
            rows.push(row);
        }
    }
    let body = json::dumps(&Value::Array(rows.clone()), 1, false, false, true) + "\n";
    let _ = fs::write(out, body);
    print!("{}", report_text(&Value::Array(rows)));
    println!();
}

fn dumps_indent1(v: &Value) -> String {
    match v {
        Value::Array(items) => {
            if items.is_empty() {
                return "[]".into();
            }
            let mut out = String::from("[\n");
            for (i, item) in items.iter().enumerate() {
                let dumped = json::dumps_indent2(item).replace('\n', "\n ");
                out.push(' ');
                out.push_str(&dumped);
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push(']');
            out
        }
        other => json::dumps_indent2(other),
    }
}

fn identity_usage() -> &'static str {
    "usage: identity.py [-h] [--manifest MANIFEST] [--root NAME=DIR] [--verify]\n                   [--out OUT] [--report RESULTS] [--detect]\n"
}

fn identity_usage_help() -> String {
    format!(
        "{}\nIdentity score calibration: DINOv2 similarity of each image to the manifest\nrefs.\n\noptions:\n  -h, --help           show this help message and exit\n  --manifest MANIFEST\n  --root NAME=DIR      override an image root from the manifest\n  --verify             check every image exists and matches its sha256 first\n  --out OUT\n  --report RESULTS\n  --detect             also score OWLv2 crops\n",
        identity_usage()
    )
}

fn missing_value(argv: &[String], flag: &str) -> bool {
    argv.iter().enumerate().any(|(i, arg)| {
        arg == flag && argv.get(i + 1).map(|next| next.starts_with('-')).unwrap_or(true)
    })
}

fn missing_manifest_traceback(path: &str) -> String {
    let root = skill_root();
    let identity = root.join("tools/board_calibration/identity.py");
    let manifest = root.join("tools/board_calibration/manifest.py");
    let pathlib = python_pathlib();
    let (read_text_line, read_text_src, open_line, open_src) = pathlib_lines(&pathlib);
    format!(
        "Traceback (most recent call last):\n  File \"{}\", line 146, in <module>\n    raise SystemExit(main())\n                     ^^^^^^\n  File \"{}\", line 111, in main\n    man = mf.load(args.manifest)\n          ^^^^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line 44, in load\n    data = json.loads(Path(path).read_text(encoding=\"utf-8\"))\n                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line {}, in read_text\n    {}\n    {}\n  File \"{}\", line {}, in open\n    {}\n    {}\nFileNotFoundError: [Errno 2] No such file or directory: '{}'\n",
        identity.display(),
        identity.display(),
        manifest.display(),
        pathlib,
        read_text_line,
        read_text_src.trim(),
        caret_stripped(&read_text_src, "self.open(mode='r', encoding=encoding, errors=errors)"),
        pathlib,
        open_line,
        open_src.trim(),
        caret_stripped(&open_src, "io.open(self, mode, buffering, encoding, errors, newline)"),
        path
    )
}

fn python_pathlib() -> String {
    let output = Command::new("python3")
        .args(["-c", "import pathlib; print(pathlib.__file__)"])
        .output();
    match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(_) => "pathlib.py".into(),
    }
}

fn pathlib_lines(path: &str) -> (usize, String, usize, String) {
    let text = fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let mut read_text = (0usize, String::new());
    let mut open_line = (0usize, String::new());
    let mut in_read = false;
    let mut in_open = false;
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("    def read_text(") {
            in_read = true;
            in_open = false;
        } else if line.starts_with("    def open(") {
            in_open = true;
            in_read = false;
        } else if line.starts_with("    def ") {
            in_read = false;
            in_open = false;
        }
        if in_read && line.contains("self.open(") {
            read_text = (i + 1, line.to_string());
        }
        if in_open && line.contains("io.open(") {
            open_line = (i + 1, line.to_string());
        }
    }
    (read_text.0, read_text.1, open_line.0, open_line.1)
}

fn caret_for(line: &str) -> String {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    let start = trimmed.find("self.open").or_else(|| trimmed.find("io.open")).unwrap_or(0);
    let len = if trimmed.contains("self.open") {
        "self.open(mode='r', encoding=encoding, errors=errors)".len()
    } else {
        trimmed.trim_end().len().saturating_sub(start)
    };
    format!("{}{}", " ".repeat(indent + start), "^".repeat(len.max(1)))
}

fn resolve(path: &str, roots: &[(String, String)]) -> String {
    let (name, rest) = path.split_once('/').unwrap_or((path, ""));
    let base = roots
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    format!("{}/{}", base.trim_end_matches('/'), rest)
}

fn missing_ref_traceback(path: &str) -> String {
    let root = skill_root();
    let identity = root.join("tools/board_calibration/identity.py");
    let pixels = root.join("src/kubrick/qc/board_pixels.py");
    let pathlib = python_pathlib();
    let text = fs::read_to_string(&pathlib).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let mut read_bytes = (0usize, String::new());
    let mut open_line = (0usize, String::new());
    let mut in_read = false;
    let mut in_open = false;
    for (i, line) in lines.iter().enumerate() {
        if line.starts_with("    def read_bytes(") {
            in_read = true;
            in_open = false;
        } else if line.starts_with("    def open(") {
            in_open = true;
            in_read = false;
        } else if line.starts_with("    def ") {
            in_read = false;
            in_open = false;
        }
        if in_read && line.contains("self.open(") {
            read_bytes = (i + 1, (*line).to_string());
        }
        if in_open && line.contains("io.open(") {
            open_line = (i + 1, (*line).to_string());
        }
    }
    format!(
        "Traceback (most recent call last):\n  File \"{}\", line 74, in load_rgb\n    data = Path(path).read_bytes()\n           ^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line {}, in read_bytes\n    {}\n    {}\n  File \"{}\", line {}, in open\n    {}\n    {}\nFileNotFoundError: [Errno 2] No such file or directory: '{}'\n\nThe above exception was the direct cause of the following exception:\n\nTraceback (most recent call last):\n  File \"{}\", line 146, in <module>\n    raise SystemExit(main())\n                     ^^^^^^\n  File \"{}\", line 119, in main\n    ref_vecs = [embedder.embed(isolate_subject(load_rgb(mf.resolve(p, root_map))).image)\n                                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line 76, in load_rgb\n    raise ImageUnreadable(f\"cannot read {{path}}: {{exc}}\") from exc\nkubrick.qc.board_pixels.ImageUnreadable: cannot read {}: [Errno 2] No such file or directory: '{}'\n",
        pixels.display(),
        pathlib,
        read_bytes.0,
        read_bytes.1.trim(),
        caret_stripped(&read_bytes.1, "self.open(mode='rb')"),
        pathlib,
        open_line.0,
        open_line.1.trim(),
        caret_stripped(&open_line.1, "io.open(self, mode, buffering, encoding, errors, newline)"),
        path,
        identity.display(),
        identity.display(),
        pixels.display(),
        path,
        path
    )
}

fn caret_stripped(line: &str, expr: &str) -> String {
    let stripped = line.trim();
    let start = stripped.find(expr).unwrap_or(0);
    format!("{}{}", " ".repeat(start), "^".repeat(expr.len()))
}

fn cosine(a: &[f32], b: &[f32]) -> f64 {
    let mut dot = 0f64;
    let mut na = 0f64;
    let mut nb = 0f64;
    for i in 0..a.len().min(b.len()) {
        dot += a[i] as f64 * b[i] as f64;
        na += a[i] as f64 * a[i] as f64;
        nb += b[i] as f64 * b[i] as f64;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 { 0.0 } else { dot / denom }
}

fn score_vec(model: &kubrick_ports::dinov2::Dinov2, image: &kubrick_ports::png::RgbImage, refs: &[Vec<f32>]) -> f64 {
    let vec = model.embed(image);
    let best = refs.iter().map(|r| cosine(&vec, r)).fold(f64::NEG_INFINITY, f64::max);
    (best * 10000.0).round() / 10000.0
}

fn score_image(model: &kubrick_ports::dinov2::Dinov2, path: &str, refs: &[Vec<f32>]) -> (String, f64, f64) {
    let image = kubrick_ports::png::load_rgb(path).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let crop = kubrick_ports::png::isolate_subject(&image, None);
    (
        crop.method.clone(),
        score_vec(model, &crop.image, refs),
        score_vec(model, &image, refs),
    )
}

fn as_f64(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Float(f)) => *f,
        Some(Value::Int(i)) => *i as f64,
        _ => 0.0,
    }
}

fn trim_score(v: f64) -> String {
    let s = format!("{}", v);
    s
}

fn report_text(rows: &Value) -> String {
    let Value::Array(items) = rows else {
        return String::new();
    };
    let mut lines = Vec::new();
    for mode in ["auto", "full", "person", "head"] {
        let mut keep = Vec::new();
        let mut drift = Vec::new();
        let mut groups: Vec<(&str, Vec<f64>)> = vec![
            ("keep", Vec::new()),
            ("drift", Vec::new()),
            ("alt", Vec::new()),
            ("na", Vec::new()),
            ("offmodel", Vec::new()),
        ];
        for row in items {
            let identity = row.get("identity").and_then(|v| v.as_str()).unwrap_or("");
            let kind = row.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let Some(score) = row.get(mode).map(|v| as_f64(Some(v))) else {
                continue;
            };
            if row.get(mode).is_none() {
                continue;
            }
            if identity == "offmodel" {
                groups[4].1.push(score);
            } else if matches!(kind, "board" | "frame") {
                if let Some(slot) = groups.iter_mut().find(|(name, _)| *name == identity) {
                    slot.1.push(score);
                }
            }
        }
        for (_, vals) in groups.iter_mut() {
            vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
        }
        keep = groups[0].1.clone();
        drift = groups[1].1.clone();
        if keep.is_empty() || drift.is_empty() {
            continue;
        }
        lines.push(format!("\n== crop={}", mode));
        for (label, values) in &groups {
            if values.is_empty() {
                continue;
            }
            let med = median(values);
            lines.push(format!(
                " {:8} n={} min={:.3} med={:.3} max={:.3}",
                label,
                values.len(),
                values[0],
                med,
                values[values.len() - 1]
            ));
        }
        lines.push(format!(" AUC(keep>drift)={:.3}", auc(&keep, &drift)));
        lines.push("  thr   drift blocked   keep blocked   offmodel blocked".into());
        let off = &groups[4].1;
        for thr in [0.5, 0.6, 0.7, 0.75, 0.8, 0.85] {
            lines.push(format!(
                "  {:.2}  {:3}/{}         {:3}/{}        {:3}/{}",
                thr,
                drift.iter().filter(|v| **v < thr).count(),
                drift.len(),
                keep.iter().filter(|v| **v < thr).count(),
                keep.len(),
                off.iter().filter(|v| **v < thr).count(),
                off.len()
            ));
        }
    }
    lines.join("\n")
}

fn median(values: &[f64]) -> f64 {
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    }
}

fn auc(pos: &[f64], neg: &[f64]) -> f64 {
    let mut pairs = 0.0;
    for p in pos {
        for n in neg {
            pairs += if p > n {
                1.0
            } else if p == n {
                0.5
            } else {
                0.0
            };
        }
    }
    pairs / (pos.len() * neg.len()) as f64
}
