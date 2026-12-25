// Port of src/kubrick/cli.py
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::env;
use std::path::{Path, PathBuf};

fn abort_router(message: &str, exit_code: i32) -> ! {
    eprint_exit(message, exit_code);
}

fn valid_intents(manifest: &Json) -> String {
    sorted_keys(manifest.get("intents").unwrap_or(&Json::Null)).join(", ")
}

fn format_top_help(manifest: &Json) -> String {
    let intents = manifest.get("intents").unwrap();
    let mut lines = vec![
        "usage: kubrick do <intent> [--action <action>] [flags]".to_string(),
        String::new(),
        "Intents:".to_string(),
    ];
    for name in sorted_keys(intents) {
        let desc = intents
            .get(&name)
            .and_then(|s| s.get_str("description"))
            .unwrap_or("");
        lines.push(format!("  {} {desc}", pad(&name, 12)));
    }
    lines.extend([
        "".into(),
        "Sugar:  kubrick recipe <name>".into(),
        "        kubrick help <intent>".into(),
        "        kubrick aliases".into(),
        "Legacy command names still work as aliases.".into(),
    ]);
    lines.join("\n") + "\n"
}

fn format_intent_help(manifest: &Json, intent: &str) -> Result<String, String> {
    let intents = manifest.get("intents").unwrap();
    let spec = match intents.get(intent) {
        Some(s) => s,
        None => {
            return Err(format!(
                "unknown intent '{intent}'; valid intents: {}",
                valid_intents(manifest)
            ))
        }
    };
    let desc = spec.get_str("description").unwrap_or("");
    let actions = spec.get("actions").unwrap();
    let default_action = spec.get_str("default_action");
    let mut lines = vec![
        format!("usage: kubrick do {intent} [--action <action>] [flags]"),
        format!("       kubrick help {intent}"),
        String::new(),
        format!("{intent}: {desc}"),
        String::new(),
        "Actions:".into(),
    ];
    for action in sorted_keys(actions) {
        let script = actions.get_str(&action).unwrap_or("");
        let mark = if default_action == Some(action.as_str()) {
            " (default)"
        } else {
            ""
        };
        lines.push(format!("  {} → {script}{mark}", pad(&action, 28)));
    }
    if intent == "check" {
        lines.push(
            "  note: action 'smoke' runs manifest, skill, and pattern-corpus validation".into(),
        );
    }
    if intent == "ledger" || intent == "operate" {
        lines.extend([
            "".into(),
            "Pass-through: the action is a leading positional token or --action.".into(),
            "Both forms are forwarded as the first argv token to the script.".into(),
            format!("  example: kubrick do {intent} <action> [flags]"),
            format!("  example: kubrick do {intent} --action <action> [flags]"),
        ]);
    } else if let Some(def) = default_action {
        if intent != "check" {
            lines.extend(["".into(), format!("Default action: {def}")]);
        }
    }
    if intent == "adapt" {
        lines.extend([
            "".into(),
            "Defaults: --provider set → provider; else build.".into(),
            "Provider grok-imagine routes to adapt_grok_imagine.py.".into(),
        ]);
    }
    if intent == "visual" {
        lines.extend([
            "".into(),
            "Defaults: --expected and --observation-input → closed-loop;".into(),
            "else --action is required.".into(),
        ]);
    }
    if intent == "check" {
        lines.extend([
            "".into(),
            "Default action: smoke (manifest + skill + corpus).".into(),
        ]);
    }
    lines.extend(["".into(), "Legacy aliases: kubrick aliases".into()]);
    Ok(lines.join("\n") + "\n")
}

fn format_aliases(manifest: &Json) -> String {
    let aliases = manifest.get("legacy_aliases").unwrap();
    let mut lines = vec![
        "Legacy command aliases (soft cutover; prefer kubrick do <intent>):".to_string(),
        String::new(),
    ];
    for name in sorted_keys(aliases) {
        let spec = aliases.get(&name).unwrap();
        let intent = spec.get_str("intent").unwrap_or("");
        let action = spec.get_str("action").unwrap_or("");
        let passthrough = matches!(spec.get("passthrough_action"), Some(Json::Bool(true)));
        let target = if passthrough {
            format!("{intent} <subcommand>")
        } else {
            let mut t = format!("do {intent} --action {action}");
            if let Some(flags) = spec.get("fixed_flags").and_then(|v| v.as_array()) {
                let joined: Vec<&str> = flags.iter().filter_map(|f| f.as_str()).collect();
                if !joined.is_empty() {
                    t.push(' ');
                    t.push_str(&joined.join(" "));
                }
            }
            t
        };
        lines.push(format!("  {} → {target}", pad(&name, 24)));
    }
    let n = aliases.as_object().map(|p| p.len()).unwrap_or(0);
    lines.extend([
        "".into(),
        format!(
            "{n} aliases. Intents: {}",
            valid_intents(manifest)
        ),
    ]);
    lines.join("\n") + "\n"
}

fn flag_value<'a>(flags: &'a [String], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i < flags.len() {
        if flags[i] == name && i + 1 < flags.len() {
            return Some(&flags[i + 1]);
        }
        let prefix = format!("{name}=");
        if flags[i].starts_with(&prefix) {
            return Some(&flags[i][prefix.len()..]);
        }
        i += 1;
    }
    None
}

fn has_flag(flags: &[String], name: &str) -> bool {
    flags.iter().any(|t| t == name || t.starts_with(&format!("{name}=")))
}

fn strip_flag(flags: &[String], name: &str) -> (Option<String>, Vec<String>) {
    let mut out = Vec::new();
    let mut value = None;
    let mut i = 0;
    while i < flags.len() {
        if value.is_none() && flags[i] == name && i + 1 < flags.len() {
            value = Some(flags[i + 1].clone());
            i += 2;
            continue;
        }
        let prefix = format!("{name}=");
        if value.is_none() && flags[i].starts_with(&prefix) {
            value = Some(flags[i][prefix.len()..].to_string());
            i += 1;
            continue;
        }
        out.push(flags[i].clone());
        i += 1;
    }
    (value, out)
}

struct IntentCall {
    intent: String,
    action: String,
    script: PathBuf,
    argv: Vec<String>,
    legacy_name: Option<String>,
}

fn select_default(intent: &str, flags: &[String], spec: &Json) -> Option<String> {
    if intent == "adapt" {
        return Some(if has_flag(flags, "--provider") {
            "provider".into()
        } else {
            "build".into()
        });
    }
    if intent == "visual" {
        if has_flag(flags, "--expected") && has_flag(flags, "--observation-input") {
            return Some("closed-loop".into());
        }
        return None;
    }
    if intent == "check" {
        return Some("smoke".into());
    }
    spec.get_str("default_action").map(|s| s.to_string())
}

fn resolve_passthrough(
    manifest: &Json,
    root: &Path,
    intent: &str,
    rest: &[String],
    legacy: Option<String>,
) -> Result<IntentCall, String> {
    let (action_flag, mut flags) = strip_flag(rest, "--action");
    let mut positional = None;
    if !flags.is_empty() && !flags[0].starts_with('-') {
        positional = Some(flags[0].clone());
        flags = flags[1..].to_vec();
    }
    if let (Some(p), Some(a)) = (&positional, &action_flag) {
        if p != a {
            return Err(format!(
                "conflicting actions for '{intent}': positional '{p}' and --action '{a}'"
            ));
        }
    }
    let action = positional.or(action_flag);
    let actions = manifest
        .get("intents")
        .and_then(|i| i.get(intent))
        .and_then(|s| s.get("actions"))
        .unwrap();
    let valid = sorted_keys(actions).join(", ");
    let Some(action) = action else {
        return Err(format!(
            "missing subcommand for '{intent}'; valid actions: {valid}"
        ));
    };
    if actions.get(&action).is_none() {
        return Err(format!(
            "unknown action '{action}' for intent '{intent}'; valid actions: {valid}"
        ));
    }
    let script = root
        .join("scripts")
        .join(actions.get_str(&action).unwrap_or(""));
    let mut argv = vec![action.clone()];
    argv.extend(flags);
    Ok(IntentCall {
        intent: intent.into(),
        action,
        script,
        argv,
        legacy_name: legacy,
    })
}

fn script_for(
    manifest: &Json,
    root: &Path,
    intent: &str,
    action: &str,
    flags: &[String],
    legacy: Option<&str>,
) -> PathBuf {
    if intent == "adapt" && action == "provider" {
        if legacy == Some("adapt-grok") || flag_value(flags, "--provider") == Some("grok-imagine")
        {
            return root.join("scripts/adapt_grok_imagine.py");
        }
        return root.join("scripts/adapt_provider.py");
    }
    let filename = manifest
        .get("intents")
        .and_then(|i| i.get(intent))
        .and_then(|s| s.get("actions"))
        .and_then(|a| a.get_str(action))
        .unwrap_or("");
    root.join("scripts").join(filename)
}

fn resolve_do(manifest: &Json, root: &Path, argv: &[String]) -> Result<IntentCall, String> {
    if argv.is_empty() {
        return Err(format!(
            "missing intent after 'do'; valid intents: {}",
            valid_intents(manifest)
        ));
    }
    let intent = &argv[0];
    let intents = manifest.get("intents").unwrap();
    let Some(spec) = intents.get(intent) else {
        return Err(format!(
            "unknown intent '{intent}'; valid intents: {}",
            valid_intents(manifest)
        ));
    };
    let rest = argv[1..].to_vec();
    if intent == "ledger" || intent == "operate" {
        return resolve_passthrough(manifest, root, intent, &rest, None);
    }
    let (action_flag, flags) = strip_flag(&rest, "--action");
    let action = action_flag.or_else(|| select_default(intent, &flags, spec));
    let actions = spec.get("actions").unwrap();
    let valid = sorted_keys(actions).join(", ");
    let Some(action) = action else {
        return Err(format!(
            "missing --action for intent '{intent}'; valid actions: {valid}"
        ));
    };
    if actions.get(&action).is_none() {
        return Err(format!(
            "unknown action '{action}' for intent '{intent}'; valid actions: {valid}"
        ));
    }
    let script = script_for(manifest, root, intent, &action, &flags, None);
    let mut argv_out = flags;
    if script.file_name().and_then(|s| s.to_str()) == Some("adapt_grok_imagine.py") {
        argv_out = strip_flag(&argv_out, "--provider").1;
    }
    Ok(IntentCall {
        intent: intent.clone(),
        action,
        script,
        argv: argv_out,
        legacy_name: None,
    })
}

fn resolve_alias(
    manifest: &Json,
    root: &Path,
    name: &str,
    rest: &[String],
) -> Result<IntentCall, String> {
    let aliases = manifest.get("legacy_aliases").unwrap();
    let Some(alias) = aliases.get(name) else {
        return Err(format!(
            "unknown command '{name}'; valid intents: {}",
            valid_intents(manifest)
        ));
    };
    let intent = alias.get_str("intent").unwrap_or("").to_string();
    let passthrough = matches!(alias.get("passthrough_action"), Some(Json::Bool(true)));
    if passthrough {
        return resolve_passthrough(manifest, root, &intent, rest, Some(name.into()));
    }
    if name == "adapt-grok" {
        return Ok(IntentCall {
            intent,
            action: alias.get_str("action").unwrap_or("").into(),
            script: root.join("scripts/adapt_grok_imagine.py"),
            argv: rest.to_vec(),
            legacy_name: Some(name.into()),
        });
    }
    if name == "design-build" {
        return Ok(IntentCall {
            intent,
            action: alias.get_str("action").unwrap_or("").into(),
            script: root.join("scripts/generate_design_spec.py"),
            argv: rest.to_vec(),
            legacy_name: Some(name.into()),
        });
    }
    let mut flags = Vec::new();
    if let Some(fixed) = alias.get("fixed_flags").and_then(|v| v.as_array()) {
        for f in fixed {
            if let Some(s) = f.as_str() {
                flags.push(s.to_string());
            }
        }
    }
    flags.extend(rest.iter().cloned());
    let (action_flag, flags) = strip_flag(&flags, "--action");
    let action = action_flag.unwrap_or_else(|| alias.get_str("action").unwrap_or("").into());
    let actions = manifest
        .get("intents")
        .and_then(|i| i.get(&intent))
        .and_then(|s| s.get("actions"))
        .unwrap();
    if actions.get(&action).is_none() {
        return Err(format!(
            "unknown action '{action}' for intent '{intent}'; valid actions: {}",
            sorted_keys(actions).join(", ")
        ));
    }
    let script = script_for(manifest, root, &intent, &action, &flags, Some(name));
    Ok(IntentCall {
        intent,
        action,
        script,
        argv: flags,
        legacy_name: Some(name.into()),
    })
}

fn resolve(manifest: &Json, root: &Path, argv: &[String]) -> Result<IntentCall, String> {
    if argv.is_empty() {
        return Err("missing command; try: kubrick do <intent> …".into());
    }
    let head = &argv[0];
    if head == "do" {
        return resolve_do(manifest, root, &argv[1..]);
    }
    if matches!(head.as_str(), "help" | "--help" | "-h") && argv.len() == 1 {
        return Err("HELP".into());
    }
    if manifest
        .get("legacy_aliases")
        .and_then(|a| a.get(head))
        .is_some()
    {
        return resolve_alias(manifest, root, head, &argv[1..]);
    }
    if manifest.get("intents").and_then(|i| i.get(head)).is_some() {
        return resolve_do(manifest, root, argv);
    }
    Err(format!(
        "unknown command '{head}'; valid intents: {}",
        valid_intents(manifest)
    ))
}

fn select_project(mut argv: Vec<String>) -> Vec<String> {
    let mut explicit = None;
    if argv.first().map(|s| s.as_str()) == Some("--project") {
        if argv.len() < 2 || argv[1].starts_with("--") {
            abort_router("--project requires a directory", 2);
        }
        explicit = Some(argv[1].clone());
        argv = argv[2..].to_vec();
    } else if let Some(first) = argv.first() {
        if let Some(rest) = first.strip_prefix("--project=") {
            explicit = Some(rest.to_string());
            argv = argv[1..].to_vec();
        }
    }
    if let Some(raw) = explicit {
        let root = PathBuf::from(&raw);
        let resolved = root.canonicalize().unwrap_or_else(|_| {
            abort_router(&format!("project path is not a directory: {raw}"), 2)
        });
        if !resolved.is_dir() {
            abort_router(
                &format!("project path is not a directory: {}", resolved.display()),
                2,
            );
        }
        env::set_var("KUBRICK_PROJECT_DIR", resolved.to_string_lossy().as_ref());
        env::set_var("KUBRICK_CALLER_CWD", resolved.to_string_lossy().as_ref());
    }
    argv
}

fn wizard_flags(argv: &[String]) -> Vec<String> {
    if argv[0] == "wizard" {
        argv[1..].to_vec()
    } else {
        argv[2..].to_vec()
    }
}

fn is_wizard(argv: &[String]) -> bool {
    if argv.is_empty() {
        return false;
    }
    argv[0] == "wizard" || (argv[0] == "do" && argv.get(1).map(|s| s.as_str()) == Some("wizard"))
}

fn execution_argv(call: &IntentCall) -> Vec<String> {
    let mut argv = call.argv.clone();
    if call.intent == "bundle"
        && call.action == "sample"
        && env::var("KUBRICK_PROJECT_DIR").ok().filter(|s| !s.is_empty()).is_some()
        && !argv.iter().any(|t| t == "--root" || t.starts_with("--root="))
    {
        argv.push("--root".into());
        argv.push(env::var("KUBRICK_PROJECT_DIR").unwrap());
    }
    if call.intent == "telemetry" {
        let mut out = vec!["--action".into(), call.action.clone()];
        out.extend(argv);
        argv = out;
    }
    if call.script.file_name().and_then(|s| s.to_str()) == Some("generate_design_spec.py") {
        return argv;
    }
    if matches!(call.intent.as_str(), "design" | "script" | "image" | "video") {
        let mut out = vec!["--surface-action".into(), call.action.clone()];
        out.extend(argv);
        return out;
    }
    argv
}

fn child_cwd(root: &Path) -> PathBuf {
    env::var("KUBRICK_PROJECT_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| root.to_path_buf())
}

fn dispatch_smoke(root: &Path, call: &IntentCall) -> ! {
    let py = python();
    for script in [
        "validate_manifest.py",
        "validate_hermes_skill.py",
        "validate_pattern_corpus.py",
    ] {
        let mut args = vec![py.clone(), root.join("scripts").join(script).to_string_lossy().into()];
        args.extend(call.argv.clone());
        let code = run_inherit(&args, &child_cwd(root), &[]);
        if code != 0 {
            std::process::exit(code);
        }
    }
    println!("check smoke: PASS");
    std::process::exit(0);
}

fn main() {
    let root = skill_root();
    let manifest = load_manifest(&root).unwrap_or_else(|e| abort_router(&e, 2));
    let mut argv: Vec<String> = env::args().skip(1).collect();
    argv = select_project(argv);
    if env::var("KUBRICK_CALLER_CWD").ok().filter(|s| !s.trim().is_empty()).is_none() {
        env::set_var(
            "KUBRICK_CALLER_CWD",
            env::current_dir().unwrap().to_string_lossy().as_ref(),
        );
    }
    if argv.first().map(|s| s.as_str()) == Some("mcp") {
        let py = python();
        let mut args = vec![
            py,
            root.join("scripts/mcp_kubrick_server.py")
                .to_string_lossy()
                .into(),
        ];
        args.extend(argv[1..].iter().cloned());
        std::process::exit(run_inherit(&args, &root, &[]));
    }

    if argv.is_empty()
        || (argv.len() == 1 && matches!(argv[0].as_str(), "-h" | "--help" | "help"))
    {
        print!("{}", format_top_help(&manifest));
        println!("\nProject: kubrick --project <directory> <command>");
        println!("Stdio:   kubrick --project <directory> mcp");
        return;
    }
    if argv[0] == "help" && argv.len() >= 2 {
        match format_intent_help(&manifest, &argv[1]) {
            Ok(text) => {
                print!("{text}");
                return;
            }
            Err(e) => abort_router(&e, 2),
        }
    }
    if argv[0] == "receipts" {
        let py = python();
        let mut args = vec![
            py,
            root.join("scripts/list_receipts.py")
                .to_string_lossy()
                .into(),
        ];
        args.extend(argv[1..].iter().cloned());
        std::process::exit(run_inherit(&args, &child_cwd(&root), &[]));
    }
    if argv[0] == "qa" && argv.len() >= 2 {
        if !matches!(argv[1].as_str(), "design" | "script" | "image" | "video") {
            abort_router("usage: kubrick qa <design|script|image|video> ...", 2);
        }
        let mut next = vec![
            "do".into(),
            argv[1].clone(),
            "--action".into(),
            "qa".into(),
        ];
        next.extend(argv[2..].iter().cloned());
        argv = next;
    }
    if argv[0] == "validate" && argv.len() >= 2 {
        argv = match argv[1].as_str() {
            "design" => {
                let mut n = vec!["do".into(), "design".into(), "--action".into(), "validate".into()];
                n.extend(argv[2..].iter().cloned());
                n
            }
            "script" => {
                let mut n = vec!["do".into(), "script".into(), "--action".into(), "diagnose".into()];
                n.extend(argv[2..].iter().cloned());
                n
            }
            "image" | "video" => {
                let mut n = vec![
                    "do".into(),
                    argv[1].clone(),
                    "--action".into(),
                    "qa".into(),
                ];
                n.extend(argv[2..].iter().cloned());
                n
            }
            _ => abort_router("usage: kubrick validate <design|script|image|video> ...", 2),
        };
    }
    if !argv.is_empty()
        && matches!(argv[0].as_str(), "design" | "script" | "image" | "video")
        && (argv.len() == 1 || (!argv[1].starts_with('-') && argv[1] != "do"))
    {
        let rest = argv[1..].to_vec();
        let action = rest.first().filter(|a| !a.starts_with('-')).cloned();
        let rest = if action.is_some() {
            rest[1..].to_vec()
        } else {
            rest
        };
        let mut next = vec!["do".into(), argv[0].clone()];
        if let Some(a) = action {
            next.push("--action".into());
            next.push(a);
        }
        next.extend(rest);
        argv = next;
    }
    if argv.first().map(|s| s.as_str()) == Some("aliases") {
        print!("{}", format_aliases(&manifest));
        return;
    }
    if argv.first().map(|s| s.as_str()) == Some("recipe") {
        if argv.len() < 2 {
            abort_router("usage: kubrick recipe <name>", 2);
        }
        let recipes = manifest.get("recipes").unwrap();
        match recipes.get(&argv[1]).and_then(|v| v.as_array()) {
            Some(items) => {
                argv = items
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect();
            }
            None => abort_router(
                &format!(
                    "unknown recipe '{}'; valid recipes: {}",
                    argv[1],
                    sorted_keys(recipes).join(", ")
                ),
                2,
            ),
        }
    }
    if is_wizard(&argv) {
        let bin = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("kubrick_wizard")))
            .unwrap_or_else(|| PathBuf::from("kubrick_wizard"));
        let mut args = vec![bin.to_string_lossy().into_owned()];
        args.extend(wizard_flags(&argv));
        if bin.exists() {
            std::process::exit(run_inherit(&args, &root, &[]));
        }
        let py = python();
        let mut pyargs = vec![
            py,
            "-c".into(),
            "import sys; sys.path.insert(0,'src'); from kubrick.runtime.kubrick_wizard import main; raise SystemExit(main(sys.argv[1:]))".into(),
        ];
        pyargs.extend(wizard_flags(&argv));
        std::process::exit(run_inherit(&pyargs, &root, &[]));
    }
    if argv.len() >= 2 && argv[0] == "do" && argv[2..].iter().any(|t| t == "-h" || t == "--help")
    {
        match format_intent_help(&manifest, &argv[1]) {
            Ok(text) => {
                print!("{text}");
                return;
            }
            Err(e) => abort_router(&e, 2),
        }
    }

    let call = match resolve(&manifest, &root, &argv) {
        Ok(c) => c,
        Err(e) if e == "HELP" => {
            print!("{}", format_top_help(&manifest));
            return;
        }
        Err(e) => abort_router(&e, 2),
    };
    let agent = env::var("KUBRICK_AGENT").ok().as_deref() == Some("1")
        || env::var("KUBRICK_QUIET").ok().as_deref() == Some("1");
    if let Some(legacy) = &call.legacy_name {
        if !agent {
            eprintln!(
                "note: `{legacy}` is a legacy alias; prefer `kubrick do {} --action {}`",
                call.intent, call.action
            );
        }
    }
    if call.intent == "check" && call.action == "smoke" {
        dispatch_smoke(&root, &call);
    }
    if call.intent == "mcp" && call.action == "serve" {
        let py = python();
        let mut args = vec![
            py,
            root.join("scripts/mcp_kubrick_server.py")
                .to_string_lossy()
                .into(),
        ];
        args.extend(call.argv.clone());
        std::process::exit(run_inherit(&args, &root, &[]));
    }
    let py = python();
    let mut args = vec![py, call.script.to_string_lossy().into_owned()];
    args.extend(execution_argv(&call));
    std::process::exit(run_inherit(&args, &child_cwd(&root), &[]));
}
