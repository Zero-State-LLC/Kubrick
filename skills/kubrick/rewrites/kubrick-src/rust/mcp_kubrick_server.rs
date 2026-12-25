// Port of src/kubrick/runtime/mcp_kubrick_server.py
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::env;
use std::io::{self, BufRead, Write};

fn respond(id: &Json, result: Option<Json>, error: Option<Json>) {
    let mut payload = vec![
        ("jsonrpc".into(), Json::Str("2.0".into())),
        ("id".into(), id.clone()),
    ];
    if let Some(err) = error {
        payload.push(("error".into(), err));
    } else {
        payload.push(("result".into(), result.unwrap_or(Json::Null)));
    }
    println!("{}", dumps(&Json::Object(payload)));
    let _ = io::stdout().flush();
}

fn mcp_intents(manifest: &Json) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(intents) = manifest.get("intents") {
        for name in sorted_keys(intents) {
            if name == "mcp" || name == "wizard" {
                continue;
            }
            names.push(name);
        }
    }
    names
}

fn operations(manifest: &Json, root: &std::path::Path) -> Vec<(String, String)> {
    let mut ops = Vec::new();
    if let Some(intents) = manifest.get("intents") {
        for intent in mcp_intents(manifest) {
            if let Some(actions) = intents.get(&intent).and_then(|s| s.get("actions")) {
                for action in sorted_keys(actions) {
                    if intent == "telemetry" && action != "status" && action != "preview" {
                        continue;
                    }
                    let script = actions.get_str(&action).unwrap_or("");
                    if root.join("scripts").join(script).is_file() {
                        ops.push((intent.clone(), action));
                    }
                }
            }
        }
    }
    ops
}

fn initialize_result(version: &str) -> Json {
    Json::Object(vec![
        ("protocolVersion".into(), Json::Str("2024-11-05".into())),
        (
            "capabilities".into(),
            Json::Object(vec![("tools".into(), Json::Object(vec![]))]),
        ),
        (
            "serverInfo".into(),
            Json::Object(vec![
                ("name".into(), Json::Str("kubrick-operators".into())),
                ("version".into(), Json::Str(version.into())),
            ]),
        ),
        (
            "instructions".into(),
            Json::Str(
                "Optional Kubrick operator surface. Use kubrick_do with intent and optional action/args. CLI remains authoritative for local work. Forge remains canonical for committed project state. Fail closed on weak evidence. Path args must remain inside the active project.".into(),
            ),
        ),
    ])
}

fn tools_list(manifest: &Json, root: &std::path::Path) -> Json {
    let ops = operations(manifest, root);
    let intents = mcp_intents(manifest);
    let providers = manifest
        .get("providers")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let mut one_of = Vec::new();
    for intent in &intents {
        let mut actions: Vec<String> = ops
            .iter()
            .filter(|(i, _)| i == intent)
            .map(|(_, a)| a.clone())
            .collect();
        actions.sort();
        one_of.push(Json::Object(vec![(
            "properties".into(),
            Json::Object(vec![
                (
                    "intent".into(),
                    Json::Object(vec![("const".into(), Json::Str(intent.clone()))]),
                ),
                (
                    "action".into(),
                    Json::Object(vec![(
                        "enum".into(),
                        Json::Array(actions.into_iter().map(Json::Str).collect()),
                    )]),
                ),
            ]),
        )]));
    }
    let schema = Json::Object(vec![
        ("type".into(), Json::Str("object".into())),
        (
            "required".into(),
            Json::Array(vec![Json::Str("intent".into())]),
        ),
        (
            "properties".into(),
            Json::Object(vec![
                (
                    "intent".into(),
                    Json::Object(vec![
                        ("type".into(), Json::Str("string".into())),
                        (
                            "enum".into(),
                            Json::Array(intents.iter().cloned().map(Json::Str).collect()),
                        ),
                    ]),
                ),
                (
                    "action".into(),
                    Json::Object(vec![("type".into(), Json::Str("string".into()))]),
                ),
                (
                    "args".into(),
                    Json::Object(vec![
                        ("type".into(), Json::Str("array".into())),
                        (
                            "items".into(),
                            Json::Object(vec![("type".into(), Json::Str("string".into()))]),
                        ),
                        (
                            "description".into(),
                            Json::Str(
                                "CLI flags after intent/action, e.g. [\"--provider\",\"keyframe\",\"--packet\",\"p.yaml\"]"
                                    .into(),
                            ),
                        ),
                    ]),
                ),
            ]),
        ),
        ("oneOf".into(), Json::Array(one_of)),
    ]);
    Json::Object(vec![(
        "tools".into(),
        Json::Array(vec![Json::Object(vec![
            ("name".into(), Json::Str("kubrick_do".into())),
            (
                "description".into(),
                Json::Str(format!(
                    "Run a local Kubrick operation. Provider adapters: {providers}. The keyframe adapter emits a create_movie payload. Paths in args must stay inside the active project."
                )),
            ),
            ("inputSchema".into(), schema),
        ])]),
    )])
}

fn error_obj(code: i64, message: &str) -> Json {
    Json::Object(vec![
        ("code".into(), Json::Int(code)),
        ("message".into(), Json::Str(message.into())),
    ])
}

fn request_error(message: &Json) -> Option<Json> {
    if !message.is_object() {
        return Some(error_obj(-32600, "invalid request"));
    }
    if message.get_str("jsonrpc") != Some("2.0") {
        return Some(error_obj(-32600, "invalid request"));
    }
    match message.get("method") {
        Some(Json::Str(m)) if !m.is_empty() => None,
        _ => Some(error_obj(-32600, "invalid request")),
    }
}

fn params_error(message: &Json) -> Option<Json> {
    if let Some(raw) = message.get("params") {
        if !matches!(raw, Json::Null) && !raw.is_object() {
            return Some(error_obj(-32602, "invalid params"));
        }
    }
    if message.get_str("method") != Some("tools/call") {
        return None;
    }
    let params = message.get("params").cloned().unwrap_or(Json::Object(vec![]));
    if !matches!(params.get("name"), Some(Json::Str(_))) {
        return Some(error_obj(-32602, "invalid params"));
    }
    if let Some(arguments) = params.get("arguments") {
        if !matches!(arguments, Json::Null) && !arguments.is_object() {
            return Some(error_obj(-32602, "invalid params"));
        }
    }
    None
}

fn handle(message: &Json, manifest: &Json, root: &std::path::Path) {
    let method = message.get_str("method").unwrap_or("");
    let id = message.get("id").cloned().unwrap_or(Json::Null);
    match method {
        "initialize" => respond(&id, Some(initialize_result(manifest.get_str("version").unwrap_or("0.15.0"))), None),
        "notifications/initialized" => {}
        "ping" => respond(&id, Some(Json::Object(vec![])), None),
        "tools/list" => respond(&id, Some(tools_list(manifest, root)), None),
        "tools/call" => {
            let params = message.get("params").cloned().unwrap_or(Json::Object(vec![]));
            let name = params.get_str("name").unwrap_or("");
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or(Json::Object(vec![]));
            respond(&id, Some(call_tool(name, &arguments, manifest, root)), None);
        }
        _ => {
            if message.get("id").is_some() {
                respond(
                    &id,
                    None,
                    Some(error_obj(-32601, &format!("Method not found: {method}"))),
                );
            }
        }
    }
}

fn call_tool(name: &str, arguments: &Json, manifest: &Json, root: &std::path::Path) -> Json {
    if name != "kubrick_do" {
        return Json::Object(vec![
            ("isError".into(), Json::Bool(true)),
            (
                "content".into(),
                Json::Array(vec![Json::Object(vec![
                    ("type".into(), Json::Str("text".into())),
                    ("text".into(), Json::Str(format!("unknown tool {name}"))),
                ])]),
            ),
        ]);
    }
    let intent = arguments.get_str("intent").unwrap_or("");
    if intent.is_empty() {
        return tool_error(
            "kubrick_do requires 'intent' (e.g. adapt, visual, check)",
            Some(Json::Object(vec![
                ("status".into(), Json::Str("NOT_COMPUTABLE".into())),
                ("exit_code".into(), Json::Int(2)),
                ("fail_closed".into(), Json::Bool(true)),
            ])),
        );
    }
    if !mcp_intents(manifest).iter().any(|i| i == intent) {
        return policy_error(&format!("intent '{intent}' is not exposed over MCP"));
    }
    let action = arguments.get_str("action");
    let mut cli = vec!["do".into(), intent.to_string()];
    if let Some(a) = action {
        cli.push("--action".into());
        cli.push(a.into());
    }
    if let Some(args) = arguments.get("args").and_then(|v| v.as_array()) {
        for item in args {
            if let Some(s) = item.as_str() {
                cli.push(s.into());
            }
        }
    }
    let py = python();
    let project = env::var("KUBRICK_PROJECT_DIR").unwrap_or_else(|_| {
        env::current_dir()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    });
    let mut cmd = vec![
        py,
        root.join("scripts/kubrick.py").to_string_lossy().into(),
        "--project".into(),
        project.clone(),
    ];
    cmd.extend(cli);
    env::set_var("CI", "1");
    env::set_var("KUBRICK_MCP_DISPATCH", "1");
    env::remove_var("KUBRICK_TELEMETRY_TOKEN");
    let (code, stdout, stderr) = run_capture(&cmd, std::path::Path::new(&project));
    let mut text = stdout;
    if !stderr.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&stderr);
    }
    if code != 0 {
        let msg = if text.trim().is_empty() {
            format!("tool failed with code {code}")
        } else {
            text.trim().to_string()
        };
        return tool_error(
            &msg,
            Some(Json::Object(vec![
                ("status".into(), Json::Str("NOT_COMPUTABLE".into())),
                ("exit_code".into(), Json::Int(code as i64)),
                ("fail_closed".into(), Json::Bool(true)),
            ])),
        );
    }
    Json::Object(vec![
        ("isError".into(), Json::Bool(false)),
        (
            "content".into(),
            Json::Array(vec![Json::Object(vec![
                ("type".into(), Json::Str("text".into())),
                ("text".into(), Json::Str(text.trim().into())),
            ])]),
        ),
        (
            "structuredContent".into(),
            Json::Object(vec![
                ("status".into(), Json::Str("OK".into())),
                ("exit_code".into(), Json::Int(0)),
                ("fail_closed".into(), Json::Bool(true)),
            ]),
        ),
    ])
}

fn tool_error(text: &str, structured: Option<Json>) -> Json {
    let mut obj = vec![
        ("isError".into(), Json::Bool(true)),
        (
            "content".into(),
            Json::Array(vec![Json::Object(vec![
                ("type".into(), Json::Str("text".into())),
                ("text".into(), Json::Str(text.into())),
            ])]),
        ),
    ];
    if let Some(s) = structured {
        obj.push(("structuredContent".into(), s));
    }
    Json::Object(obj)
}

fn policy_error(exc: &str) -> Json {
    tool_error(
        &format!("MCP arg policy rejection: {exc}"),
        Some(Json::Object(vec![
            ("status".into(), Json::Str("INVALID_COMMAND".into())),
            ("exit_code".into(), Json::Int(2)),
            ("fail_closed".into(), Json::Bool(true)),
            ("code".into(), Json::Str("MCP_ARG_POLICY".into())),
        ])),
    )
}

fn max_bytes() -> usize {
    env::var("KUBRICK_MCP_MAX_BYTES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(1_048_576)
}

fn main() {
    let root = skill_root();
    let manifest = load_manifest(&root).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    let stdin = io::stdin();
    let mut lock = stdin.lock();
    loop {
        let mut raw = Vec::new();
        let cap = max_bytes();
        let n = {
            let mut buf = Vec::new();
            match lock.read_until(b'\n', &mut buf) {
                Ok(0) => return,
                Ok(_) => {
                    raw = buf;
                    raw.len()
                }
                Err(_) => return,
            }
        };
        if n > cap {
            respond(
                &Json::Null,
                None,
                Some(error_obj(
                    -32600,
                    &format!("request exceeds {cap} bytes"),
                )),
            );
            continue;
        }
        let text = match String::from_utf8(raw) {
            Ok(s) => s.trim().to_string(),
            Err(_) => {
                respond(&Json::Null, None, Some(error_obj(-32700, "parse error")));
                continue;
            }
        };
        if text.is_empty() {
            continue;
        }
        match parse_json(&text) {
            Err(_) => respond(&Json::Null, None, Some(error_obj(-32700, "parse error"))),
            Ok(message) => {
                if let Some(err) = request_error(&message) {
                    let id = if message.is_object() && message.get("id").is_some() {
                        message.get("id").cloned().unwrap()
                    } else {
                        Json::Null
                    };
                    respond(&id, None, Some(err));
                    continue;
                }
                if let Some(err) = params_error(&message) {
                    respond(
                        message.get("id").unwrap_or(&Json::Null),
                        None,
                        Some(err),
                    );
                    continue;
                }
                handle(&message, &manifest, &root);
            }
        }
    }
}
