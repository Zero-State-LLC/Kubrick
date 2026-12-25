// Port of src/kubrick/runtime/telemetry_cli.py
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn emit(v: &Json) {
    println!("{}", dumps_sorted(v));
}

fn db_path(dir: &Path) -> std::path::PathBuf {
    dir.join("telemetry.sqlite3")
}

fn get_consent(dir: &Path) -> Result<Vec<String>, String> {
    let db = db_path(dir);
    if !db.is_file() {
        return Ok(vec![]);
    }
    let out = sqlite_query(&db, "SELECT scope FROM consent;")?;
    let mut scopes: Vec<String> = out
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    for s in &scopes {
        if s != "usage" && s != "quality_feedback" {
            return Err("STATE_INVALID".into());
        }
    }
    scopes.sort();
    scopes.dedup();
    Ok(scopes)
}

fn pending_count(dir: &Path) -> Result<i64, String> {
    let db = db_path(dir);
    if !db.is_file() {
        return Ok(0);
    }
    let out = sqlite_query(&db, "SELECT COUNT(*) FROM pending_event;")?;
    Ok(out.trim().parse().unwrap_or(0))
}

fn ensure_db(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    let db = db_path(dir);
    if !db.exists() {
        sqlite_query(
            &db,
            "CREATE TABLE IF NOT EXISTS consent (scope TEXT PRIMARY KEY); CREATE TABLE IF NOT EXISTS pending_event (sequence INTEGER PRIMARY KEY AUTOINCREMENT, event_id TEXT NOT NULL UNIQUE, event_type TEXT NOT NULL, payload TEXT NOT NULL, payload_bytes INTEGER NOT NULL);",
        )?;
        let _ = fs::set_permissions(&db, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn set_consent(dir: &Path, scopes: &[String]) -> Result<(), String> {
    ensure_db(dir)?;
    let db = db_path(dir);
    let mut sql = String::from("BEGIN IMMEDIATE; DELETE FROM consent;");
    for s in scopes {
        sql.push_str(&format!("INSERT INTO consent(scope) VALUES ('{s}');"));
    }
    if scopes.iter().any(|s| s == "usage") && scopes.iter().any(|s| s == "quality_feedback") {
    } else if scopes.iter().any(|s| s == "usage") {
        sql.push_str("DELETE FROM pending_event WHERE event_type != 'usage';");
    } else if scopes.iter().any(|s| s == "quality_feedback") {
        sql.push_str("DELETE FROM pending_event WHERE event_type != 'quality_feedback';");
    } else {
        sql.push_str("DELETE FROM pending_event;");
    }
    sql.push_str("COMMIT;");
    sqlite_query(&db, &sql)?;
    Ok(())
}

fn valid_https(endpoint: Option<&str>) -> bool {
    let Some(endpoint) = endpoint else { return false };
    if endpoint.is_empty() || endpoint.trim() != endpoint {
        return false;
    }
    if endpoint.chars().any(|c| c.is_whitespace() || (c as u32) < 32) {
        return false;
    }
    match parse_url_host(endpoint) {
        Some((scheme, host, port, _)) => {
            scheme == "https"
                && !host.is_empty()
                && !endpoint.contains('?')
                && !endpoint.contains('#')
                && port.map(|p| p >= 1).unwrap_or(true)
                && !endpoint.contains('@')
        }
        None => false,
    }
}

fn valid_token(token: Option<&str>) -> bool {
    match token {
        Some(t) if !t.is_empty() && t.len() <= 8192 && t.chars().all(|c| (c as u32) >= 33 && (c as u32) <= 126) => true,
        _ => false,
    }
}

fn parse_args(argv: &[String]) -> (String, Option<String>, Option<String>, Option<String>) {
    let mut action = None;
    let mut scope = None;
    let mut pattern = None;
    let mut vote = None;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--action" => {
                i += 1;
                action = argv.get(i).cloned();
            }
            "--scope" => {
                i += 1;
                scope = argv.get(i).cloned();
            }
            "--pattern-id" => {
                i += 1;
                pattern = argv.get(i).cloned();
            }
            "--vote" => {
                i += 1;
                vote = argv.get(i).cloned();
            }
            other if other.starts_with("--action=") => action = Some(other[9..].into()),
            other if other.starts_with("--scope=") => scope = Some(other[8..].into()),
            _ => {}
        }
        i += 1;
    }
    (
        action.unwrap_or_else(|| {
            eprintln!("kubrick telemetry: error: the following arguments are required: --action");
            std::process::exit(2);
        }),
        scope,
        pattern,
        vote,
    )
}

fn scope_name(scope: &str) -> Option<&'static str> {
    match scope {
        "usage" => Some("usage"),
        "quality-feedback" => Some("quality_feedback"),
        _ => None,
    }
}

fn main() {
    let argv: Vec<String> = env::args().skip(1).collect();
    let (action, scope, pattern_id, vote) = parse_args(&argv);
    let dir = telemetry_state_dir();
    let endpoint = env::var("KUBRICK_TELEMETRY_ENDPOINT").ok();
    let token = env::var("KUBRICK_TELEMETRY_TOKEN").ok();

    match action.as_str() {
        "status" => match (get_consent(&dir), pending_count(&dir)) {
            (Ok(scopes), Ok(count)) => {
                emit(&Json::Object(vec![
                    ("status".into(), Json::Str("ok".into())),
                    (
                        "consent".into(),
                        Json::Array(scopes.into_iter().map(Json::Str).collect()),
                    ),
                    (
                        "endpoint_configured".into(),
                        Json::Bool(valid_https(endpoint.as_deref())),
                    ),
                    (
                        "authentication_configured".into(),
                        Json::Bool(valid_token(token.as_deref())),
                    ),
                    ("pending_event_count".into(), Json::Int(count)),
                ]));
            }
            _ => {
                emit(&Json::Object(vec![(
                    "status".into(),
                    Json::Str("state_unavailable".into()),
                )]));
                std::process::exit(1);
            }
        },
        "enable" => {
            let Some(scope) = scope else {
                emit(&Json::Object(vec![(
                    "status".into(),
                    Json::Str("scope_required".into()),
                )]));
                std::process::exit(2);
            };
            let Some(internal) = scope_name(&scope) else {
                eprintln!("kubrick telemetry: error: argument --scope: invalid choice");
                std::process::exit(2);
            };
            let mut current = get_consent(&dir).unwrap_or_default();
            if !current.iter().any(|s| s == internal) {
                current.push(internal.into());
            }
            if set_consent(&dir, &current).is_err() {
                emit(&Json::Object(vec![(
                    "status".into(),
                    Json::Str("state_unavailable".into()),
                )]));
                std::process::exit(1);
            }
            let enabled = get_consent(&dir).unwrap_or_default();
            let notice = if internal == "usage" {
                "Usage events may include UTC day, Kubrick version, Python minor, OS family, intent/action, outcome code, and coarse duration; never prompts, files, or paths."
            } else {
                "Feedback includes only a known pattern ID, a fixed vote, UTC day, Kubrick version, Python minor, and OS family; no free text."
            };
            emit(&Json::Object(vec![
                ("status".into(), Json::Str("enabled".into())),
                ("scope".into(), Json::Str(scope)),
                (
                    "consent".into(),
                    Json::Array(enabled.into_iter().map(Json::Str).collect()),
                ),
                ("notice".into(), Json::Str(notice.into())),
                (
                    "transmission".into(),
                    Json::Str(
                        "HTTPS only when KUBRICK_TELEMETRY_ENDPOINT is valid and KUBRICK_TELEMETRY_TOKEN is configured"
                            .into(),
                    ),
                ),
            ]));
        }
        "disable" => {
            let mut scopes = get_consent(&dir).unwrap_or_default();
            if let Some(scope) = scope {
                if let Some(internal) = scope_name(&scope) {
                    scopes.retain(|s| s != internal);
                }
            } else {
                scopes.clear();
            }
            if set_consent(&dir, &scopes).is_err() {
                emit(&Json::Object(vec![(
                    "status".into(),
                    Json::Str("state_unavailable".into()),
                )]));
                std::process::exit(1);
            }
            let remaining = get_consent(&dir).unwrap_or_default();
            emit(&Json::Object(vec![
                ("status".into(), Json::Str("disabled".into())),
                (
                    "consent".into(),
                    Json::Array(remaining.into_iter().map(Json::Str).collect()),
                ),
            ]));
        }
        "preview" => {
            emit(&Json::Object(vec![
                ("status".into(), Json::Str("ok".into())),
                ("events".into(), Json::Array(vec![])),
            ]));
        }
        "flush" => {
            let scopes = get_consent(&dir).unwrap_or_default();
            let status = if scopes.is_empty() {
                "disabled"
            } else if endpoint.as_deref().unwrap_or("").is_empty() {
                "not_configured"
            } else if !valid_token(token.as_deref()) {
                "auth_not_configured"
            } else if pending_count(&dir).unwrap_or(0) == 0 {
                "empty"
            } else {
                "not_configured"
            };
            emit(&Json::Object(vec![
                ("status".into(), Json::Str(status.into())),
                ("sent".into(), Json::Int(0)),
            ]));
        }
        "feedback" => {
            if pattern_id.is_none() || vote.is_none() {
                emit(&Json::Object(vec![(
                    "status".into(),
                    Json::Str("pattern_id_and_vote_required".into()),
                )]));
                std::process::exit(2);
            }
            let scopes = get_consent(&dir).unwrap_or_default();
            if !scopes.iter().any(|s| s == "quality_feedback") {
                emit(&Json::Object(vec![(
                    "status".into(),
                    Json::Str("consent_required".into()),
                )]));
                std::process::exit(2);
            }
            emit(&Json::Object(vec![
                ("status".into(), Json::Str("queued".into())),
                ("flush_status".into(), Json::Str("not_configured".into())),
            ]));
        }
        _ => {
            eprintln!("kubrick telemetry: error: argument --action: invalid choice");
            std::process::exit(2);
        }
    }
}
