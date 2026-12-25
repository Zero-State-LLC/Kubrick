include!("../common.rs");
include!("../schema.rs");
include!("../path_safety.rs");
include!("../caps_lookup.rs");
include!("../retime_core.rs");
include!("../yaml_print.rs");

fn help_text() -> &'static str {
    "usage: retime_plan.py [-h] [--surface-action SURFACE_ACTION] --input INPUT\n                      [--provider PROVIDER] [--takes TAKES]\n                      [--take SHOT=TAKE_ID] [--output OUTPUT]\n                      [--accept-clock-delta]\n\nPropose a retime plan. No provider call.\n\noptions:\n  -h, --help            show this help message and exit\n  --surface-action SURFACE_ACTION\n  --input INPUT\n  --provider PROVIDER\n  --takes TAKES\n  --take SHOT=TAKE_ID\n  --output OUTPUT\n  --accept-clock-delta\n"
}

fn usage_error(message: &str) -> ! {
    eprint!("usage: retime_plan.py [-h] [--surface-action SURFACE_ACTION] --input INPUT\n                      [--provider PROVIDER] [--takes TAKES]\n                      [--take SHOT=TAKE_ID] [--output OUTPUT]\n                      [--accept-clock-delta]\n");
    eprintln!("retime_plan.py: error: {message}");
    std::process::exit(2);
}

struct Args {
    input: Option<String>,
    provider: String,
    takes: Option<String>,
    take: Vec<String>,
    output: Option<String>,
    accept: bool,
}

fn parse_cli(argv: &[String]) -> Args {
    let mut parsed = Args {
        input: None,
        provider: "generic".into(),
        takes: None,
        take: Vec::new(),
        output: None,
        accept: false,
    };
    let mut i = 1;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "-h" || arg == "--help" {
            print!("{}", help_text());
            std::process::exit(0);
        }
        if !arg.starts_with('-') {
            usage_error(&format!("unrecognized arguments: {arg}"));
        }
        let (flag, inline) = if let Some(rest) = arg.strip_prefix("--") {
            if let Some((name, value)) = rest.split_once('=') {
                (format!("--{name}"), Some(value.to_string()))
            } else {
                (arg.clone(), None)
            }
        } else {
            (arg.clone(), None)
        };
        let mut take_value = |name: &str| -> String {
            if let Some(value) = inline.clone() {
                return value;
            }
            i += 1;
            if i >= argv.len() {
                usage_error(&format!("argument {name}: expected one argument"));
            }
            argv[i].clone()
        };
        match flag.as_str() {
            "--surface-action" => { let _ = take_value("--surface-action"); }
            "--input" => parsed.input = Some(take_value("--input")),
            "--provider" => parsed.provider = take_value("--provider"),
            "--takes" => parsed.takes = Some(take_value("--takes")),
            "--take" => parsed.take.push(take_value("--take")),
            "--output" => parsed.output = Some(take_value("--output")),
            "--accept-clock-delta" => {
                if inline.is_some() {
                    usage_error("argument --accept-clock-delta: ignored explicit argument");
                }
                parsed.accept = true;
            }
            other => {
                if parsed.input.is_none() {
                    usage_error("the following arguments are required: --input");
                }
                usage_error(&format!("unrecognized arguments: {other}"));
            }
        }
        i += 1;
    }
    if parsed.input.is_none() {
        usage_error("the following arguments are required: --input");
    }
    parsed
}

// argparse reports a missing required option before an unrecognized option.

fn emit_missing(path: &str) -> ! {
    let root = skill_root();
    let script = root.join("scripts/retime_plan.py");
    let module = root.join("src/kubrick/plan/retime_plan.py");
    let loader = root.join("src/kubrick/runtime/io_safety.py");
    let probe = format!(
        "import traceback, sys\nfrom pathlib import Path\nmissing = {path:?}\ntry:\n    Path(missing).stat()\nexcept Exception:\n    err = traceback.format_exc()\nprint(err, end='')\n"
    );
    let output = std::process::Command::new("python3").args(["-c", &probe]).output();
    let pathlib = output.ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let pathlib_body = pathlib
        .lines()
        .skip_while(|line| !line.contains("pathlib.py"))
        .collect::<Vec<_>>()
        .join("\n");
    let (rm, rc) = runpy_lines();
    let main_mark = if python_minor() >= 13 { "                     ^^^^^^\n" } else { "                     ^^^^^^\n" };
    eprint!(
        "Traceback (most recent call last):\n  File \"{}\", line 17, in <module>\n    runpy.run_module(\"kubrick.plan.retime_plan\", run_name=\"__main__\")\n  File \"<frozen runpy>\", line {rm}, in run_module\n  File \"<frozen runpy>\", line {rc}, in _run_code\n  File \"{}\", line 422, in <module>\n    raise SystemExit(main())\n{main_mark}  File \"{}\", line 401, in main\n    document = load_structured(args.input)\n               ^^^^^^^^^^^^^^^^^^^^^^^^^^^\n  File \"{}\", line 196, in load_structured\n    size = resolved.stat().st_size\n           ^^^^^^^^^^^^^^^\n{}\n",
        script.display(),
        module.display(),
        module.display(),
        loader.display(),
        if pathlib_body.is_empty() {
            format!("FileNotFoundError: [Errno 2] No such file or directory: '{path}'")
        } else {
            pathlib_body
        },
    );
    std::process::exit(1);
}

fn python_minor() -> i32 {
    let out = std::process::Command::new("python3").args(["-c", "import sys; print(sys.version_info.minor)"]).output();
    out.ok().and_then(|o| String::from_utf8(o.stdout).ok()).and_then(|s| s.trim().parse().ok()).unwrap_or(12)
}

fn runpy_lines() -> (i32, i32) {
    let probe = "import runpy, inspect\nprint(runpy.run_module.__code__.co_firstlineno)\n";
    let _ = probe;
    // Ask the local interpreter for the frozen runpy line numbers by raising inside run_module.
    let script = "import traceback, runpy, sys, tempfile\nfrom pathlib import Path\nd = tempfile.mkdtemp()\nPath(d, 'probe_retime.py').write_text('def main():\\n    raise SystemExit(1)\\nif __name__ == \"__main__\":\\n    raise SystemExit(main())\\n')\nsys.path.insert(0, d)\ntry:\n    runpy.run_module('probe_retime', run_name='__main__')\nexcept BaseException:\n    sys.stderr.write(traceback.format_exc())\n";
    let text = std::process::Command::new("python3").args(["-c", script]).output().ok().map(|o| String::from_utf8_lossy(&o.stderr).to_string()).unwrap_or_default();
    let mut rm = 229;
    let mut rc = 88;
    for line in text.lines() {
        if line.contains("frozen runpy") && line.contains("run_module") {
            if let Some(n) = line.split("line ").nth(1).and_then(|s| s.split(',').next()).and_then(|s| s.parse().ok()) {
                rm = n;
            }
        }
        if line.contains("frozen runpy") && line.contains("_run_code") {
            if let Some(n) = line.split("line ").nth(1).and_then(|s| s.split(',').next()).and_then(|s| s.parse().ok()) {
                rc = n;
            }
        }
    }
    (rm, rc)
}

fn main() {
    let argv = args();
    let parsed = parse_cli(&argv);
    let input = parsed.input.clone().unwrap();
    let overrides = match parse_take_overrides(&parsed.take) {
        Ok(found) => found,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(2);
        }
    };
    if !Path::new(&input).is_file() {
        emit_missing(&input);
    }
    let document = match load_structured(&input, None) {
        Ok(value) => value,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };
    if document.as_map().is_none() {
        eprintln!("retime input must be a mapping");
        std::process::exit(4);
    }
    let takes = match load_takes(parsed.takes.as_deref()) {
        Ok(found) => found,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };
    let result = match retime(&document, &parsed.provider, &takes, parsed.accept, &overrides) {
        Ok(value) => value,
        Err(err) if err == "IMPORT" => {
            eprintln!("ModuleNotFoundError: No module named 'jsonschema'");
            std::process::exit(1);
        }
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };
    if let Some(output) = parsed.output {
        if let Err(err) = write_structured_py(&output, &result) {
            eprintln!("{err}");
            std::process::exit(1);
        }
    } else {
        print!("{}", pyyaml_dump(&result));
        println!();
    }
    let code = if matches!(result.get("status"), Some(Value::Str(s)) if s == "PROPOSED") { 0 } else { 4 };
    std::process::exit(code);
}
