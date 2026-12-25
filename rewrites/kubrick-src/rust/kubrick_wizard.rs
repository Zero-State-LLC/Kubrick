// Port of src/kubrick/runtime/kubrick_wizard.py
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

const ANSWERS_SCHEMA: &str = "kubrick-wizard-answers.v1";
const PLAN_SCHEMA: &str = "kubrick-wizard-plan.v1";

fn allowed_keys() -> BTreeSet<&'static str> {
    [
        "schema", "intent", "action", "brief", "ledger", "storyboard_plan", "provider", "mode",
        "out", "packet", "expected", "observation", "query", "project", "allow_mutate",
        "extra_flags", "output",
    ]
    .into_iter()
    .collect()
}

fn mutating(intent: &str, action: &str) -> bool {
    matches!(
        (intent, action),
        ("ledger", "mutate")
            | ("learn", "evolve")
            | ("operate", "convergence-lock")
            | ("operate", "motif-mutation")
    )
}

fn preset(name: &str) -> Option<Json> {
    let pairs: Vec<(&str, Json)> = match name {
        "storyboard-compile" => vec![
            ("schema", Json::Str(ANSWERS_SCHEMA.into())),
            ("intent", Json::Str("compile".into())),
            ("action", Json::Str("run".into())),
            ("mode", Json::Str("storyboard".into())),
            ("provider", Json::Str("grok-imagine".into())),
        ],
        "verify" => vec![
            ("schema", Json::Str(ANSWERS_SCHEMA.into())),
            ("intent", Json::Str("check".into())),
            ("action", Json::Str("smoke".into())),
        ],
        "visual-qa" => vec![
            ("schema", Json::Str(ANSWERS_SCHEMA.into())),
            ("intent", Json::Str("visual".into())),
            ("action", Json::Str("closed-loop".into())),
        ],
        "adapt-provider" => vec![
            ("schema", Json::Str(ANSWERS_SCHEMA.into())),
            ("intent", Json::Str("adapt".into())),
            ("action", Json::Str("provider".into())),
        ],
        "ledger-init" => vec![
            ("schema", Json::Str(ANSWERS_SCHEMA.into())),
            ("intent", Json::Str("ledger".into())),
            ("action", Json::Str("init".into())),
        ],
        "design-build" => vec![
            ("schema", Json::Str(ANSWERS_SCHEMA.into())),
            ("intent", Json::Str("design".into())),
            ("action", Json::Str("build".into())),
        ],
        "retrieve" => vec![
            ("schema", Json::Str(ANSWERS_SCHEMA.into())),
            ("intent", Json::Str("retrieve".into())),
            ("action", Json::Str("retrieve".into())),
        ],
        _ => return None,
    };
    Some(Json::Object(
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    ))
}

fn preset_names() -> Vec<&'static str> {
    let mut n = vec![
        "adapt-provider",
        "design-build",
        "ledger-init",
        "retrieve",
        "storyboard-compile",
        "verify",
        "visual-qa",
    ];
    n.sort();
    n
}

fn group_of(intent: &str) -> &'static str {
    match intent {
        "compile" | "retrieve" | "adapt" | "storyboard" | "design" | "bundle" => "creative",
        "check" | "mcp" | "wizard" => "meta",
        _ => "ops",
    }
}

fn wizard_err(msg: &str) -> ! {
    eprintln!("wizard error: {msg}");
    std::process::exit(2);
}

fn load_answers(path: &str) -> Json {
    let text = if path == "-" {
        read_stdin()
    } else {
        fs::read_to_string(path).unwrap_or_else(|e| {
            wizard_err(&format!(
                "cannot read answers file: [Errno 2] No such file or directory: '{path}'"
            ));
            let _ = e;
            String::new()
        })
    };
    match parse_json(&text) {
        Ok(Json::Object(p)) => Json::Object(p),
        Ok(_) => wizard_err("answers must be a JSON object"),
        Err(e) => wizard_err(&format!("answers must be valid JSON: {e}")),
    }
}

fn merge_preset(preset_name: Option<&str>, answers: Option<Json>) -> Json {
    let mut base = Json::Object(vec![]);
    if let Some(name) = preset_name {
        match preset(name) {
            Some(p) => base = p,
            None => wizard_err(&format!("unknown preset: {name}")),
        }
    }
    if let Some(Json::Object(ans)) = answers {
        if let Json::Object(pairs) = &mut base {
            for (k, v) in ans {
                if let Some(slot) = pairs.iter_mut().find(|(ek, _)| ek == &k) {
                    slot.1 = v;
                } else {
                    pairs.push((k, v));
                }
            }
        }
    }
    if let Json::Object(pairs) = &mut base {
        if !pairs.iter().any(|(k, _)| k == "schema") {
            pairs.push(("schema".into(), Json::Str(ANSWERS_SCHEMA.into())));
        }
    }
    base
}

fn obj_set(obj: &mut Json, key: &str, val: Json) {
    if let Json::Object(pairs) = obj {
        if let Some(slot) = pairs.iter_mut().find(|(k, _)| k == key) {
            slot.1 = val;
        } else {
            pairs.push((key.into(), val));
        }
    }
}

fn truthy(v: Option<&Json>) -> bool {
    match v {
        None | Some(Json::Null) => false,
        Some(Json::Bool(false)) => false,
        Some(Json::Str(s)) if s.is_empty() => false,
        Some(Json::Array(a)) if a.is_empty() => false,
        _ => true,
    }
}

fn validate_answers(answers: &Json, manifest: &Json) -> Json {
    let keys = allowed_keys();
    let mut unknown: Vec<String> = answers
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| !keys.contains(k.as_str()))
        .collect();
    unknown.sort();
    if !unknown.is_empty() {
        wizard_err(&format!("unknown keys: {unknown:?}"));
    }
    if answers.get_str("schema") != Some(ANSWERS_SCHEMA) {
        wizard_err(&format!("schema must be {ANSWERS_SCHEMA}"));
    }
    let intent = answers.get_str("intent").unwrap_or("");
    let intents = manifest.get("intents").unwrap();
    let Some(spec) = intents.get(intent) else {
        wizard_err(&format!("unknown intent: {intent}"));
        unreachable!()
    };
    if intent == "wizard" {
        wizard_err("wizard cannot target intent wizard");
    }
    let mut out = answers.clone();
    if out.get("allow_mutate").is_none() {
        obj_set(&mut out, "allow_mutate", Json::Bool(false));
    }
    if !matches!(out.get("allow_mutate"), Some(Json::Bool(_))) {
        wizard_err("allow_mutate must be a JSON boolean");
    }
    let mut action = out.get_str("action").map(|s| s.to_string());
    if action.is_none() {
        action = spec.get_str("default_action").map(|s| s.to_string());
        if let Some(a) = &action {
            obj_set(&mut out, "action", Json::Str(a.clone()));
        }
    }
    let Some(action) = action else {
        wizard_err(&format!("action required for intent {intent}"));
        unreachable!()
    };
    let actions = spec.get("actions").unwrap();
    if actions.get(&action).is_none() {
        wizard_err(&format!("unknown action '{action}' for intent {intent}"));
    }
    let allow = matches!(out.get("allow_mutate"), Some(Json::Bool(true)));
    if mutating(intent, &action) && !allow {
        wizard_err(&format!("{intent}/{action} requires allow_mutate: true"));
    }
    let mut missing = Vec::new();
    if intent == "adapt" && action == "provider" {
        if !truthy(out.get("packet")) {
            missing.push("packet");
        }
        if !truthy(out.get("provider")) {
            missing.push("provider");
        }
    } else if intent == "visual" && matches!(action.as_str(), "compare" | "closed-loop" | "correct")
    {
        if action != "closed-loop" {
            if !truthy(out.get("expected")) {
                missing.push("expected");
            }
            if !truthy(out.get("observation")) {
                missing.push("observation");
            }
        }
    } else if intent == "retrieve" {
        if !truthy(out.get("query")) && !truthy(out.get("brief")) {
            missing.push("query");
        }
    }
    if !missing.is_empty() {
        wizard_err(&format!("missing required fields: {missing:?}"));
    }
    if let Some(flags) = out.get("extra_flags") {
        if !flags.is_array() {
            wizard_err("extra_flags must be a list of strings");
        }
    }
    out
}

fn add_opt(argv: &mut Vec<String>, answers: &Json, flag: &str, key: &str) {
    if truthy(answers.get(key)) {
        argv.push(flag.into());
        argv.push(match answers.get(key).unwrap() {
            Json::Str(s) => s.clone(),
            other => dumps(other),
        });
    }
}

fn resolve_plan(answers: &Json, run: bool) -> Json {
    let intent = answers.get_str("intent").unwrap();
    let action = answers.get_str("action").unwrap();
    let allow = answers.get("allow_mutate").cloned().unwrap_or(Json::Bool(false));
    let allow_s = match allow {
        Json::Bool(true) => "True",
        _ => "False",
    };
    let mut safety = vec![
        Json::Str("print-only unless --run".into()),
        Json::Str(format!("allow_mutate {allow_s}")),
    ];
    let mut argv = vec![
        "do".to_string(),
        intent.to_string(),
        "--action".into(),
        action.to_string(),
    ];
    if intent == "compile" {
        if run && !truthy(answers.get("brief")) {
            wizard_err("compile --run requires brief");
        }
        if run && !truthy(answers.get("out")) {
            wizard_err("compile --run requires out");
        }
        if !truthy(answers.get("brief")) {
            safety.push(Json::Str(
                "warning: brief missing, required for --run".into(),
            ));
        }
        if !truthy(answers.get("out")) {
            safety.push(Json::Str("warning: out missing, required for --run".into()));
        }
        add_opt(&mut argv, answers, "--brief", "brief");
        add_opt(&mut argv, answers, "--ledger", "ledger");
        add_opt(&mut argv, answers, "--storyboard-plan", "storyboard_plan");
        add_opt(&mut argv, answers, "--mode", "mode");
        add_opt(&mut argv, answers, "--provider", "provider");
        add_opt(&mut argv, answers, "--out", "out");
    } else if intent == "check" {
    } else if intent == "adapt" {
        add_opt(&mut argv, answers, "--packet", "packet");
        add_opt(&mut argv, answers, "--provider", "provider");
        add_opt(&mut argv, answers, "--output", "output");
        add_opt(&mut argv, answers, "--out", "out");
    } else if intent == "visual" {
        add_opt(&mut argv, answers, "--expected", "expected");
        add_opt(&mut argv, answers, "--observation", "observation");
        add_opt(&mut argv, answers, "--out", "out");
    } else if intent == "ledger" {
        add_opt(&mut argv, answers, "--project", "project");
        add_opt(&mut argv, answers, "--out", "out");
    } else if intent == "retrieve" {
        add_opt(&mut argv, answers, "--brief", "brief");
        if truthy(answers.get("query")) && !truthy(answers.get("brief")) {
            argv.push("--brief".into());
            argv.push(answers.get_str("query").unwrap_or("").into());
        }
        add_opt(&mut argv, answers, "--out", "out");
    } else {
        add_opt(&mut argv, answers, "--out", "out");
        add_opt(&mut argv, answers, "--brief", "brief");
        add_opt(&mut argv, answers, "--packet", "packet");
    }
    if let Some(flags) = answers.get("extra_flags").and_then(|v| v.as_array()) {
        for tok in flags {
            match tok.as_str() {
                Some(s) => argv.push(s.into()),
                None => wizard_err("extra_flags entries must be strings"),
            }
        }
    }
    Json::Object(vec![
        ("schema".into(), Json::Str(PLAN_SCHEMA.into())),
        ("group".into(), Json::Str(group_of(intent).into())),
        ("intent".into(), Json::Str(intent.into())),
        ("action".into(), Json::Str(action.into())),
        (
            "argv".into(),
            Json::Array(argv.into_iter().map(Json::Str).collect()),
        ),
        (
            "rationale".into(),
            Json::Str(format!("Plan for do {intent} --action {action}.")),
        ),
        ("safety".into(), Json::Array(safety)),
        ("run".into(), Json::Bool(run)),
    ])
}

fn quote_arg(s: &str) -> String {
    if s.is_empty()
        || s.chars()
            .any(|c| matches!(c, ' ' | '\t' | '\n' | '"' | '\'' | '$' | '&' | '|' | ';' | '<' | '>'))
    {
        dumps(&Json::Str(s.into()))
    } else {
        s.into()
    }
}

fn format_human(plan: &Json) -> String {
    let argv = plan.get("argv").and_then(|v| v.as_array()).unwrap();
    let line = argv
        .iter()
        .filter_map(|v| v.as_str())
        .map(quote_arg)
        .collect::<Vec<_>>()
        .join(" ");
    let safety = plan
        .get("safety")
        .and_then(|v| v.as_array())
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    let tail = if matches!(plan.get("run"), Some(Json::Bool(true))) {
        "(will execute via --run)\n"
    } else {
        "Print-only. Re-run with --run to execute.\n"
    };
    format!(
        "Kubrick wizard plan: {}/{}/{}\n{}\nSafety: {safety}\n\npython3 scripts/kubrick.py {line}\n\n{tail}",
        plan.get_str("group").unwrap(),
        plan.get_str("intent").unwrap(),
        plan.get_str("action").unwrap(),
        plan.get_str("rationale").unwrap(),
    )
}

fn parse_args(argv: &[String]) -> (String, Option<String>, Option<String>, bool, bool) {
    let mut action = "plan".to_string();
    let mut answers = None;
    let mut preset = None;
    let mut run = false;
    let mut json = false;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--action" => {
                i += 1;
                action = argv.get(i).cloned().unwrap_or_default();
            }
            "--answers" => {
                i += 1;
                answers = argv.get(i).cloned();
            }
            "--preset" => {
                i += 1;
                preset = argv.get(i).cloned();
            }
            "--print-only" => {}
            "--run" => run = true,
            "--json" => json = true,
            other if other.starts_with("--action=") => {
                action = other[9..].into();
            }
            other if other.starts_with("--answers=") => {
                answers = Some(other[10..].into());
            }
            other if other.starts_with("--preset=") => {
                preset = Some(other[9..].into());
            }
            _ => {}
        }
        i += 1;
    }
    (action, answers, preset, run, json)
}

fn main() {
    let root = skill_root();
    let manifest = load_manifest(&root).unwrap_or_else(|e| wizard_err(&e));
    let argv: Vec<String> = env::args().skip(1).collect();
    let (action, answers_path, preset_name, run, json) = parse_args(&argv);
    if action != "plan" {
        eprintln!("wizard error: unknown action '{action}'; valid actions: plan");
        std::process::exit(2);
    }
    let answers_in = answers_path.as_deref().map(load_answers);
    let raw = if preset_name.is_some() || answers_in.is_some() {
        merge_preset(preset_name.as_deref(), answers_in)
    } else {
        eprintln!(
            "wizard: non-interactive use requires --answers and/or --preset (Hermes Desktop: collect fields in chat, then pass --answers)"
        );
        std::process::exit(2);
    };
    let answers = validate_answers(&raw, &manifest);
    let plan = resolve_plan(&answers, run);
    if json {
        print!("{}", dumps_indent(&plan, 2, true) + "\n");
    } else {
        print!("{}", format_human(&plan));
    }
    let _ = io::stdout().flush();
    if !run {
        return;
    }
    let argv_plan: Vec<String> = plan
        .get("argv")
        .and_then(|v| v.as_array())
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();
    if argv_plan.get(0).map(|s| s.as_str()) == Some("wizard")
        || (argv_plan.get(0).map(|s| s.as_str()) == Some("do")
            && argv_plan.get(1).map(|s| s.as_str()) == Some("wizard"))
    {
        eprintln!("wizard error: refusing to dispatch wizard");
        std::process::exit(2);
    }
    let py = python();
    let mut args = vec![
        py,
        Path::new(&root)
            .join("scripts/kubrick.py")
            .to_string_lossy()
            .into(),
    ];
    args.extend(argv_plan);
    std::process::exit(run_inherit(&args, &root, &[]));
}
