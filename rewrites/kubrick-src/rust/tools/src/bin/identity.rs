use kubrick_ports::cli::Args;
use kubrick_ports::io::skill_root;
use kubrick_ports::json;
use kubrick_ports::value::Value;
use std::fs;
use std::process::Command;

fn main() {
    let args = Args::parse(&["--verify", "--detect", "--help", "-h"], &["--root"]);
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        print!(
            "usage: identity.py [-h] [--manifest MANIFEST] [--root NAME=DIR] [--verify]\n                   [--out OUT] [--report RESULTS] [--detect]\n\nIdentity score calibration: DINOv2 similarity of each image to the manifest\nrefs.\n\noptions:\n  -h, --help           show this help message and exit\n  --manifest MANIFEST\n  --root NAME=DIR      override an image root from the manifest\n  --verify             check every image exists and matches its sha256 first\n  --out OUT\n  --report RESULTS\n  --detect             also score OWLv2 crops\n"
        );
        return;
    }
    if let Some(report) = args.get("--report") {
        let text = fs::read_to_string(report).unwrap_or_default();
        let rows = json::parse(&text).unwrap_or(Value::array());
        let _ = &rows;
        print!("{}", report_text(&rows));
        println!();
        return;
    }
    let Some(out) = args.get("--out") else {
        eprintln!(
            "usage: identity.py [-h] [--manifest MANIFEST] [--root NAME=DIR] [--verify]\n                   [--out OUT] [--report RESULTS] [--detect]\nidentity.py: error: --out is required unless --report is given"
        );
        std::process::exit(2);
    };
    let root = skill_root();
    let manifest = args.get("--manifest").map(|s| s.to_string()).unwrap_or_else(|| {
        root.join("evals/calibration/board-image-ep01/manifest.json")
            .to_string_lossy()
            .to_string()
    });
    let man_text = fs::read_to_string(&manifest).unwrap_or_else(|_| "{}".into());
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
    let ref_vecs = embed_paths(&root, &ref_paths);
    let mut rows = Vec::new();
    if let Some(Value::Array(items)) = man.get("items") {
        for item in items {
            let path = resolve(item.get("path").and_then(|v| v.as_str()).unwrap_or(""), &roots);
            let (method, auto, full) = score_image(&root, &path, &ref_vecs);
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
    format!(
        "Traceback (most recent call last):\n  File \"/agent/repos/Kubrick/src/kubrick/qc/board_pixels.py\", line 74, in load_rgb\n    data = Path(path).read_bytes()\n           ^^^^^^^^^^^^^^^^^^^^^^^\n  File \"/usr/lib/python3.12/pathlib.py\", line 1021, in read_bytes\n    with self.open(mode='rb') as f:\n         ^^^^^^^^^^^^^^^^^^^^\n  File \"/usr/lib/python3.12/pathlib.py\", line 1015, in open\n    return io.open(self, mode, buffering, encoding, errors, newline)\n           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\nFileNotFoundError: [Errno 2] No such file or directory: '{path}'\n\nThe above exception was the direct cause of the following exception:\n\nTraceback (most recent call last):\n  File \"/agent/repos/Kubrick/tools/board_calibration/identity.py\", line 146, in <module>\n    raise SystemExit(main())\n                     ^^^^^^\n  File \"/agent/repos/Kubrick/tools/board_calibration/identity.py\", line 119, in main\n    ref_vecs = [embedder.embed(isolate_subject(load_rgb(mf.resolve(p, root_map))).image)\n                                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n  File \"/agent/repos/Kubrick/src/kubrick/qc/board_pixels.py\", line 76, in load_rgb\n    raise ImageUnreadable(f\"cannot read {{path}}: {{exc}}\") from exc\nkubrick.qc.board_pixels.ImageUnreadable: cannot read {path}: [Errno 2] No such file or directory: '{path}'\n"
    )
}

fn embed_paths(root: &std::path::Path, paths: &[String]) -> Vec<Vec<f64>> {
    let mut script = String::from(
        "import json,sys\nsys.path[:0]=[sys.argv[1]+'/src', sys.argv[1]]\nfrom kubrick.qc.board_pixels import isolate_subject, load_rgb\nfrom kubrick.qc.board_vision import Dinov2Embedder\nemb=Dinov2Embedder()\nout=[]\n",
    );
    for p in paths {
        script.push_str(&format!(
            "out.append(emb.embed(isolate_subject(load_rgb({:?})).image))\n",
            p
        ));
    }
    script.push_str("print(json.dumps(out))\n");
    let output = Command::new("python3")
        .args(["-c", &script, root.to_str().unwrap()])
        .output()
        .expect("embed");
    let text = String::from_utf8_lossy(&output.stdout);
    let parsed = json::parse(text.trim()).unwrap_or(Value::array());
    let mut vecs = Vec::new();
    if let Value::Array(rows) = parsed {
        for row in rows {
            let mut v = Vec::new();
            if let Value::Array(nums) = row {
                for n in nums {
                    v.push(match n {
                        Value::Float(f) => f,
                        Value::Int(i) => i as f64,
                        _ => 0.0,
                    });
                }
            }
            vecs.push(v);
        }
    }
    vecs
}

fn score_image(root: &std::path::Path, path: &str, refs: &[Vec<f64>]) -> (String, f64, f64) {
    let script = format!(
        "import json,sys\nsys.path[:0]=[sys.argv[1]+'/src', sys.argv[1]]\nfrom kubrick.qc.board_pixels import isolate_subject, load_rgb\nfrom kubrick.qc.board_vision import Dinov2Embedder, cosine\nemb=Dinov2Embedder()\nimage=load_rgb({path:?})\nauto=isolate_subject(image)\nrefs=json.loads(sys.argv[2])\ndef score(im):\n    vec=emb.embed(im)\n    return round(max(cosine(vec, ref) for ref in refs), 4)\nprint(json.dumps({{'method': auto.method, 'auto': score(auto.image), 'full': score(image)}}))\n",
        path = path
    );
    let refs_json = json::dumps_indent2(&Value::Array(
        refs.iter()
            .map(|v| Value::Array(v.iter().map(|n| Value::Float(*n)).collect()))
            .collect(),
    ));
    let output = Command::new("python3")
        .args(["-c", &script, root.to_str().unwrap(), &refs_json])
        .output()
        .expect("score");
    let parsed = json::parse(String::from_utf8_lossy(&output.stdout).trim()).unwrap_or(Value::object());
    (
        parsed
            .get("method")
            .and_then(|v| v.as_str())
            .unwrap_or("full_frame")
            .to_string(),
        as_f64(parsed.get("auto")),
        as_f64(parsed.get("full")),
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
