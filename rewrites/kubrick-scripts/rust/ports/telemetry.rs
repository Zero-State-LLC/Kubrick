include!("../common.rs");

fn state_dir() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".into());
    let configured = env::var("XDG_STATE_HOME").unwrap_or_default();
    let root = if !configured.is_empty() && Path::new(&configured).is_absolute() {
        PathBuf::from(configured)
    } else {
        PathBuf::from(home).join(".local/state")
    };
    root.join("kubrick/telemetry")
}

fn sqlite(db: &Path, sql: &str) -> Result<String, String> {
    let output = std::process::Command::new("sqlite3")
        .arg(db)
        .arg(sql)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn db_path(dir: &Path) -> PathBuf {
    dir.join("telemetry.sqlite3")
}

fn ensure_db(dir: &Path, create: bool) -> Result<Option<PathBuf>, String> {
    let db = db_path(dir);
    if !create && !db.exists() {
        return Ok(None);
    }
    if dir.is_symlink() || db.is_symlink() {
        return Err("STATE_PATH_UNSAFE".into());
    }
    if create {
        fs::create_dir_all(dir).map_err(|_| "STATE_UNAVAILABLE".to_string())?;
        let _ = std::process::Command::new("chmod").args(["700", &dir.to_string_lossy()]).status();
        if !db.exists() {
            fs::write(&db, "").map_err(|_| "STATE_UNAVAILABLE".to_string())?;
        }
        let _ = std::process::Command::new("chmod").args(["600", &db.to_string_lossy()]).status();
    } else if !db.is_file() {
        return Ok(None);
    }
    sqlite(&db, "CREATE TABLE IF NOT EXISTS consent (scope TEXT PRIMARY KEY); CREATE TABLE IF NOT EXISTS pending_event (sequence INTEGER PRIMARY KEY AUTOINCREMENT, event_id TEXT NOT NULL UNIQUE, event_type TEXT NOT NULL, payload TEXT NOT NULL, payload_bytes INTEGER NOT NULL);")?;
    Ok(Some(db))
}

fn consent(dir: &Path) -> Result<Vec<String>, String> {
    let Some(db) = ensure_db(dir, false)? else { return Ok(vec![]) };
    let text = sqlite(&db, "SELECT scope FROM consent;")?;
    let mut scopes: Vec<String> = text.lines().filter(|l| !l.is_empty()).map(|l| l.to_string()).collect();
    if scopes.iter().any(|s| s != "usage" && s != "quality_feedback") {
        return Err("STATE_INVALID".into());
    }
    scopes.sort();
    Ok(scopes)
}

fn set_consent(dir: &Path, scopes: &[String]) -> Result<(), String> {
    let db = ensure_db(dir, true)?.ok_or("STATE_UNAVAILABLE")?;
    let mut sql = String::from("BEGIN IMMEDIATE; DELETE FROM consent;");
    for scope in scopes {
        sql.push_str(&format!("INSERT INTO consent(scope) VALUES ('{scope}');"));
    }
    let has_usage = scopes.iter().any(|s| s == "usage");
    let has_feedback = scopes.iter().any(|s| s == "quality_feedback");
    if has_usage && has_feedback {
    } else if has_usage {
        sql.push_str("DELETE FROM pending_event WHERE event_type != 'usage';");
    } else if has_feedback {
        sql.push_str("DELETE FROM pending_event WHERE event_type != 'quality_feedback';");
    } else {
        sql.push_str("DELETE FROM pending_event;");
    }
    sql.push_str("COMMIT;");
    sqlite(&db, &sql)?;
    Ok(())
}

fn valid_endpoint(endpoint: Option<&str>) -> bool {
    let Some(endpoint) = endpoint else { return false };
    if endpoint.is_empty() || endpoint.trim() != endpoint || endpoint.chars().any(|c| c.is_whitespace() || (c as u32) < 32) {
        return false;
    }
    let Some(rest) = endpoint.strip_prefix("https://") else { return false };
    if rest.contains('?') || rest.contains('#') || rest.contains('@') {
        return false;
    }
    let hostport = rest.split('/').next().unwrap_or("");
    if hostport.is_empty() {
        return false;
    }
    if let Some((host, port)) = hostport.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return false;
        }
        match port.parse::<u16>() {
            Ok(n) if n >= 1 => true,
            _ => false,
        }
    } else {
        !hostport.is_empty()
    }
}

fn valid_token(token: Option<&str>) -> bool {
    match token {
        Some(token) if !token.is_empty() && token.len() <= 8192 && token.bytes().all(|b| (33..=126).contains(&b)) => true,
        _ => false,
    }
}

fn allowed_actions() -> Vec<(String, Vec<String>)> {
    let root = skill_root();
    let text = fs::read_to_string(root.join("kubrick.manifest.yaml")).unwrap_or_default();
    let manifest = if text.trim_start().starts_with('{') {
        parse_json(&text).unwrap_or(Value::Map(vec![]))
    } else {
        parse_yaml(&text).unwrap_or(Value::Map(vec![]))
    };
    let mut out = Vec::new();
    if let Some(Value::Map(intents)) = manifest.get("intents") {
        for (name, spec) in intents {
            let mut actions = Vec::new();
            if let Some(Value::Map(map)) = spec.get("actions") {
                for (action, _) in map {
                    actions.push(action.clone());
                }
            }
            out.push((name.clone(), actions));
        }
    }
    out
}

fn action_allowed(allowed: &[(String, Vec<String>)], intent: &str, action: &str) -> bool {
    allowed.iter().any(|(name, actions)| name == intent && actions.iter().any(|a| a == action))
}

fn pattern_ids() -> Vec<String> {
    let root = skill_root();
    let version = fs::read_to_string(root.join("VERSION")).unwrap_or_default().trim().to_string();
    let path = root.join(format!("references/telemetry-catalogs/{version}.json"));
    let Ok(text) = fs::read_to_string(path) else { return vec![] };
    let Ok(payload) = parse_json(&text) else { return vec![] };
    if payload.get_str("kubrick_version") != version {
        return vec![];
    }
    let mut ids = Vec::new();
    if let Some(Value::List(items)) = payload.get("pattern_ids") {
        for item in items {
            if let Some(id) = item.as_str() {
                if pattern_ok(id) {
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids
}

fn pattern_ok(id: &str) -> bool {
    (1..=96).contains(&id.len()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn slug_ok(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase())
        && value.len() <= 32
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn uuid_ok(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 36 && b[8] == b'-' && b[13] == b'-' && b[18] == b'-' && b[23] == b'-' && b[14] == b'4'
        && matches!(b[19], b'8' | b'9' | b'a' | b'b')
        && b.iter().enumerate().all(|(i, c)| matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

fn validate_event(event: &Value, allowed: &[(String, Vec<String>)], patterns: &[String], feedback: bool) -> Result<Value, String> {
    let Some(map) = event.as_map() else { return Err("EVENT_FIELDS_INVALID".into()) };
    let fields = ["schema_version","event_id","event_day","kubrick_version","python_minor","platform","event_type","intent","action","result","reason_code","duration_bucket","pattern_id","user_vote"];
    if map.len() != fields.len() || fields.iter().any(|f| event.get(f).is_none()) {
        return Err("EVENT_FIELDS_INVALID".into());
    }
    if event.get_str("schema_version") != "1" { return Err("SCHEMA_VERSION_INVALID".into()); }
    let event_id = event.get_str("event_id");
    if !uuid_ok(&event_id) { return Err("EVENT_ID_INVALID".into()); }
    let day = event.get_str("event_day");
    if day.len() != 10 || day.as_bytes().get(4) != Some(&b'-') { return Err("EVENT_DAY_INVALID".into()); }
    let version = event.get_str("kubrick_version");
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) || version.len() > 32 {
        return Err("VERSION_INVALID".into());
    }
    let minor = event.get_str("python_minor");
    if !(minor.starts_with("3.") && (1..=2).contains(&(minor.len() - 2)) && minor[2..].chars().all(|c| c.is_ascii_digit())) {
        return Err("PYTHON_VERSION_INVALID".into());
    }
    if !matches!(event.get_str("platform").as_str(), "linux" | "macos" | "windows" | "other") {
        return Err("PLATFORM_INVALID".into());
    }
    let event_type = event.get_str("event_type");
    if event_type != "usage" && event_type != "quality_feedback" { return Err("EVENT_TYPE_INVALID".into()); }
    let intent = event.get_str("intent");
    let action = event.get_str("action");
    if !slug_ok(&intent) || !slug_ok(&action) || !action_allowed(allowed, &intent, &action) {
        return Err("INTENT_ACTION_NOT_ALLOWED".into());
    }
    if event_type == "usage" {
        let result = event.get_str("result");
        let reason = event.get("reason_code");
        let ok = match result.as_str() {
            "success" => matches!(reason, Some(Value::Null) | None),
            "failure" => matches!(reason, Some(Value::Str(code)) if code.starts_with("EXIT_CODE_")),
            "not_computable" => matches!(reason, Some(Value::Str(code)) if code == "EXIT_CODE_4_NOT_COMPUTABLE"),
            _ => return Err("RESULT_INVALID".into()),
        };
        if !ok { return Err("REASON_CODE_INVALID".into()); }
        if !matches!(event.get_str("duration_bucket").as_str(), "lt_100ms" | "100_499ms" | "500_1999ms" | "2_10s" | "gt_10s") {
            return Err("DURATION_BUCKET_INVALID".into());
        }
        if !matches!(event.get("pattern_id"), Some(Value::Null) | None) || !matches!(event.get("user_vote"), Some(Value::Null) | None) {
            return Err("USAGE_EVENT_HAS_FEEDBACK".into());
        }
    } else {
        if !matches!(event.get("result"), Some(Value::Null) | None) { return Err("RESULT_INVALID".into()); }
        if !matches!(event.get("reason_code"), Some(Value::Null) | None) { return Err("REASON_CODE_INVALID".into()); }
        if !matches!(event.get("duration_bucket"), Some(Value::Null) | None) { return Err("DURATION_BUCKET_INVALID".into()); }
        if !feedback { return Err("FEEDBACK_NOT_ENABLED".into()); }
        let pattern = event.get_str("pattern_id");
        if !patterns.iter().any(|p| p == &pattern) { return Err("PATTERN_ID_NOT_ALLOWED".into()); }
        if !matches!(event.get_str("user_vote").as_str(), "useful" | "mixed" | "not_useful") {
            return Err("USER_VOTE_INVALID".into());
        }
    }
    Ok(event.clone())
}

fn pending_count(dir: &Path) -> Result<i64, String> {
    let Some(db) = ensure_db(dir, false)? else { return Ok(0) };
    let text = sqlite(&db, "SELECT COUNT(*) FROM pending_event;")?;
    Ok(text.trim().parse().unwrap_or(0))
}

fn pending_events(dir: &Path, allowed: &[(String, Vec<String>)], patterns: &[String]) -> Result<Vec<Value>, String> {
    let scopes = consent(dir)?;
    if scopes.is_empty() { return Ok(vec![]); }
    let Some(db) = ensure_db(dir, false)? else { return Ok(vec![]) };
    let text = sqlite(&db, "SELECT sequence, event_type, payload FROM pending_event ORDER BY sequence;")?;
    let mut events = Vec::new();
    let mut invalid = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '|');
        let sequence = parts.next().unwrap_or("");
        let event_type = parts.next().unwrap_or("");
        let payload = parts.next().unwrap_or("");
        if !scopes.iter().any(|s| s == event_type) { continue; }
        let parsed = parse_json(payload);
        let validated = parsed.ok().and_then(|candidate| validate_event(&candidate, allowed, patterns, scopes.iter().any(|s| s == "quality_feedback")).ok());
        let Some(validated) = validated else { invalid.push(sequence.to_string()); continue };
        if validated.get_str("event_type") != event_type { invalid.push(sequence.to_string()); continue; }
        let mut next = events.clone();
        next.push(validated.clone());
        let batch = Value::Map(vec![
            ("schema_version".into(), Value::Str("1".into())),
            ("events".into(), Value::List(next)),
        ]);
        let bytes = dumps_sorted_compact(&batch).len();
        if events.len() >= 20 || bytes > 32768 { break; }
        events.push(validated);
    }
    if !invalid.is_empty() {
        let sql = invalid.iter().map(|s| format!("DELETE FROM pending_event WHERE sequence = {s};")).collect::<String>();
        sqlite(&db, &sql)?;
    }
    Ok(events)
}

fn queue_event(dir: &Path, event: &Value, allowed: &[(String, Vec<String>)], patterns: &[String]) -> Result<bool, String> {
    let scopes = consent(dir)?;
    let event_type = event.get_str("event_type");
    if !scopes.iter().any(|s| s == &event_type) { return Ok(false); }
    let validated = validate_event(event, allowed, patterns, scopes.iter().any(|s| s == "quality_feedback"))?;
    let payload = dumps_sorted_compact(&validated);
    let payload_bytes = payload.len();
    if payload_bytes > 4096 { return Err("EVENT_TOO_LARGE".into()); }
    let db = ensure_db(dir, true)?.ok_or("STATE_UNAVAILABLE")?;
    let current = consent(dir)?;
    if !current.iter().any(|s| s == &event_type) { return Ok(false); }
    let id = validated.get_str("event_id").replace('\'', "");
    let existing = sqlite(&db, &format!("SELECT payload FROM pending_event WHERE event_id = '{id}';"))?;
    if !existing.trim().is_empty() {
        if existing.trim() != payload { return Err("EVENT_ID_COLLISION".into()); }
        return Ok(true);
    }
    let stats = sqlite(&db, "SELECT COUNT(*), COALESCE(SUM(payload_bytes), 0) FROM pending_event;")?;
    let mut bits = stats.trim().split('|');
    let count: i64 = bits.next().unwrap_or("0").parse().unwrap_or(0);
    let size: i64 = bits.next().unwrap_or("0").parse().unwrap_or(0);
    if count >= 500 || size + payload_bytes as i64 > 1_048_576 { return Ok(false); }
    let escaped = payload.replace('\'', "''");
    sqlite(&db, &format!("INSERT INTO pending_event(event_id, event_type, payload, payload_bytes) VALUES ('{id}', '{event_type}', '{escaped}', {payload_bytes});"))?;
    Ok(true)
}

fn acknowledge(dir: &Path, ids: &[String]) -> Result<(), String> {
    let Some(db) = ensure_db(dir, false)? else { return Ok(()) };
    let sql = ids.iter().map(|id| format!("DELETE FROM pending_event WHERE event_id = '{}';", id.replace('\'', ""))).collect::<String>();
    sqlite(&db, &sql)?;
    Ok(())
}

fn flush(dir: &Path, endpoint: Option<&str>, token: Option<&str>, allowed: &[(String, Vec<String>)], patterns: &[String]) -> (String, i64) {
    let scopes = match consent(dir) {
        Ok(scopes) => scopes,
        Err(_) => return ("unavailable".into(), 0),
    };
    if scopes.is_empty() { return ("disabled".into(), 0); }
    let Some(endpoint) = endpoint.filter(|e| !e.is_empty()) else { return ("not_configured".into(), 0) };
    if !valid_endpoint(Some(endpoint)) { return ("invalid_endpoint".into(), 0); }
    if !valid_token(token) { return ("auth_not_configured".into(), 0); }
    let events = match pending_events(dir, allowed, patterns) {
        Ok(events) => events,
        Err(_) => return ("failed".into(), 0),
    };
    if events.is_empty() { return ("empty".into(), 0); }
    let current = consent(dir).unwrap_or_default();
    let events: Vec<Value> = events.into_iter().filter(|e| current.iter().any(|s| s == &e.get_str("event_type"))).collect();
    if events.is_empty() { return ("disabled".into(), 0); }
    let payload = dumps_sorted_compact(&Value::Map(vec![
        ("schema_version".into(), Value::Str("1".into())),
        ("events".into(), Value::List(events.clone())),
    ]));
    if payload.len() > 32768 { return ("invalid_batch".into(), 0); }
    let output = std::process::Command::new("curl")
        .args([
            "-sS", "-o", "/dev/null", "-w", "%{http_code}",
            "--max-time", "0.5",
            "-X", "POST",
            "-H", "Content-Type: application/json",
            "-H", &format!("Authorization: Bearer {}", token.unwrap_or("")),
            "-H", "User-Agent: KubrickTelemetry/1",
            "--data-binary", &payload,
            endpoint,
        ])
        .output();
    let code = output.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    if code != "202" { return ("failed".into(), 0); }
    let ids: Vec<String> = events.iter().map(|e| e.get_str("event_id")).collect();
    if acknowledge(dir, &ids).is_err() { return ("failed".into(), 0); }
    ("accepted".into(), events.len() as i64)
}

fn emit(value: &Value) {
    println!("{}", dumps_sorted_compact_spaced(value));
}

fn dumps_sorted_compact_spaced(v: &Value) -> String {
    // json.dumps(..., sort_keys=True) uses default separators (", ", ": ").
    dumps_sorted(v)
}

fn print_help() {
    println!("usage: kubrick telemetry [-h] --action");
    println!("                         {{status,enable,disable,preview,flush,feedback}}");
    println!("                         [--scope {{usage,quality-feedback}}]");
    println!("                         [--pattern-id PATTERN_ID]");
    println!("                         [--vote {{useful,mixed,not_useful}}]");
    println!();
    println!("Inspect and control opt-in, privacy-minimal Kubrick telemetry.");
    println!();
    println!("options:");
    println!("  -h, --help            show this help message and exit");
    println!("  --action {{status,enable,disable,preview,flush,feedback}}");
    println!("  --scope {{usage,quality-feedback}}");
    println!("  --pattern-id PATTERN_ID");
    println!("  --vote {{useful,mixed,not_useful}}");
}

fn usage_error(message: &str) -> ! {
    eprintln!("usage: kubrick telemetry [-h] --action");
    eprintln!("                         {{status,enable,disable,preview,flush,feedback}}");
    eprintln!("                         [--scope {{usage,quality-feedback}}]");
    eprintln!("                         [--pattern-id PATTERN_ID]");
    eprintln!("                         [--vote {{useful,mixed,not_useful}}]");
    eprintln!("kubrick telemetry: error: {message}");
    std::process::exit(2);
}

fn python_minor() -> String {
    let output = std::process::Command::new("python3").args(["-c", "import sys; print(f'{sys.version_info.major}.{sys.version_info.minor}')"]).output();
    output.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|| "3.12".into())
}

fn utc_day() -> String {
    let output = std::process::Command::new("python3").args(["-c", "import datetime as dt; print(dt.datetime.now(dt.timezone.utc).date().isoformat())"]).output();
    output.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn uuid4() -> String {
    let output = std::process::Command::new("python3").args(["-c", "import uuid; print(uuid.uuid4())"]).output();
    output.ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn main() {
    let args = args();
    if flag_present(&args, "-h") || flag_present(&args, "--help") {
        print_help();
        return;
    }
    let action = flag_value(&args, "--action");
    let Some(action) = action else { usage_error("the following arguments are required: --action"); };
    let choices = ["status", "enable", "disable", "preview", "flush", "feedback"];
    if !choices.contains(&action.as_str()) {
        usage_error(&format!("argument --action: invalid choice: '{action}' (choose from 'status', 'enable', 'disable', 'preview', 'flush', 'feedback')"));
    }
    let dir = state_dir();
    let endpoint = env::var("KUBRICK_TELEMETRY_ENDPOINT").ok();
    let token = env::var("KUBRICK_TELEMETRY_TOKEN").ok();
    let allowed = allowed_actions();
    match action.as_str() {
        "status" => match (consent(&dir), pending_count(&dir)) {
            (Ok(scopes), Ok(count)) => {
                emit(&Value::Map(vec![
                    ("status".into(), Value::Str("ok".into())),
                    ("consent".into(), Value::List(scopes.into_iter().map(Value::Str).collect())),
                    ("endpoint_configured".into(), Value::Bool(valid_endpoint(endpoint.as_deref()))),
                    ("authentication_configured".into(), Value::Bool(valid_token(token.as_deref()))),
                    ("pending_event_count".into(), Value::Int(count)),
                ]));
            }
            _ => { emit(&Value::Map(vec![("status".into(), Value::Str("state_unavailable".into()))])); std::process::exit(1); }
        },
        "enable" => {
            let Some(scope) = flag_value(&args, "--scope") else {
                emit(&Value::Map(vec![("status".into(), Value::Str("scope_required".into()))]));
                std::process::exit(2);
            };
            let stored = if scope == "quality-feedback" { "quality_feedback" } else { "usage" };
            let mut current = consent(&dir).unwrap_or_else(|_| { emit(&Value::Map(vec![("status".into(), Value::Str("state_unavailable".into()))])); std::process::exit(1); });
            if !current.iter().any(|s| s == stored) { current.push(stored.into()); }
            if set_consent(&dir, &current).is_err() {
                emit(&Value::Map(vec![("status".into(), Value::Str("state_unavailable".into()))]));
                std::process::exit(1);
            }
            let enabled = consent(&dir).unwrap_or_default();
            let notice = if stored == "usage" {
                "Usage events may include UTC day, Kubrick version, Python minor, OS family, intent/action, outcome code, and coarse duration; never prompts, files, or paths."
            } else {
                "Feedback includes only a known pattern ID, a fixed vote, UTC day, Kubrick version, Python minor, and OS family; no free text."
            };
            emit(&Value::Map(vec![
                ("status".into(), Value::Str("enabled".into())),
                ("scope".into(), Value::Str(scope)),
                ("consent".into(), Value::List(enabled.into_iter().map(Value::Str).collect())),
                ("notice".into(), Value::Str(notice.into())),
                ("transmission".into(), Value::Str("HTTPS only when KUBRICK_TELEMETRY_ENDPOINT is valid and KUBRICK_TELEMETRY_TOKEN is configured".into())),
            ]));
        }
        "disable" => {
            let mut scopes = consent(&dir).unwrap_or_else(|_| { emit(&Value::Map(vec![("status".into(), Value::Str("state_unavailable".into()))])); std::process::exit(1); });
            if let Some(scope) = flag_value(&args, "--scope") {
                let stored = if scope == "quality-feedback" { "quality_feedback" } else { "usage" };
                scopes.retain(|s| s != stored);
            } else {
                scopes.clear();
            }
            if set_consent(&dir, &scopes).is_err() {
                emit(&Value::Map(vec![("status".into(), Value::Str("state_unavailable".into()))]));
                std::process::exit(1);
            }
            let remaining = consent(&dir).unwrap_or_default();
            emit(&Value::Map(vec![
                ("status".into(), Value::Str("disabled".into())),
                ("consent".into(), Value::List(remaining.into_iter().map(Value::Str).collect())),
            ]));
        }
        "preview" => {
            let scopes = consent(&dir).unwrap_or_else(|_| { emit(&Value::Map(vec![("status".into(), Value::Str("queue_unavailable".into())), ("events".into(), Value::List(vec![]))])); std::process::exit(1); });
            let patterns = if scopes.iter().any(|s| s == "quality_feedback") { pattern_ids() } else { vec![] };
            match pending_events(&dir, &allowed, &patterns) {
                Ok(events) => emit(&Value::Map(vec![("status".into(), Value::Str("ok".into())), ("events".into(), Value::List(events))])),
                Err(_) => { emit(&Value::Map(vec![("status".into(), Value::Str("queue_unavailable".into())), ("events".into(), Value::List(vec![]))])); std::process::exit(1); }
            }
        }
        "flush" => {
            if consent(&dir).is_err() {
                emit(&Value::Map(vec![("status".into(), Value::Str("state_unavailable".into())), ("sent".into(), Value::Int(0))]));
                std::process::exit(1);
            }
            let scopes = consent(&dir).unwrap_or_default();
            let patterns = if scopes.iter().any(|s| s == "quality_feedback") { pattern_ids() } else { vec![] };
            let (status, sent) = flush(&dir, endpoint.as_deref(), token.as_deref(), &allowed, &patterns);
            emit(&Value::Map(vec![("status".into(), Value::Str(status.clone())), ("sent".into(), Value::Int(sent))]));
            if !matches!(status.as_str(), "disabled" | "not_configured" | "auth_not_configured" | "empty" | "accepted") {
                std::process::exit(1);
            }
        }
        "feedback" => {
            let pattern = flag_value(&args, "--pattern-id");
            let vote = flag_value(&args, "--vote");
            if pattern.is_none() || vote.is_none() {
                emit(&Value::Map(vec![("status".into(), Value::Str("pattern_id_and_vote_required".into()))]));
                std::process::exit(2);
            }
            let scopes = consent(&dir).unwrap_or_default();
            if !scopes.iter().any(|s| s == "quality_feedback") {
                emit(&Value::Map(vec![("status".into(), Value::Str("consent_required".into()))]));
                std::process::exit(2);
            }
            let patterns = pattern_ids();
            let version = fs::read_to_string(skill_root().join("VERSION")).unwrap_or_default().trim().to_string();
            let event = Value::Map(vec![
                ("schema_version".into(), Value::Str("1".into())),
                ("event_id".into(), Value::Str(uuid4())),
                ("event_day".into(), Value::Str(utc_day())),
                ("kubrick_version".into(), Value::Str(version)),
                ("python_minor".into(), Value::Str(python_minor())),
                ("platform".into(), Value::Str("linux".into())),
                ("event_type".into(), Value::Str("quality_feedback".into())),
                ("intent".into(), Value::Str("telemetry".into())),
                ("action".into(), Value::Str("feedback".into())),
                ("result".into(), Value::Null),
                ("reason_code".into(), Value::Null),
                ("duration_bucket".into(), Value::Null),
                ("pattern_id".into(), Value::Str(pattern.unwrap())),
                ("user_vote".into(), Value::Str(vote.unwrap())),
            ]);
            match queue_event(&dir, &event, &allowed, &patterns) {
                Ok(true) => {}
                Ok(false) => { emit(&Value::Map(vec![("status".into(), Value::Str("queue_full_or_consent_changed".into()))])); std::process::exit(1); }
                Err(_) => { emit(&Value::Map(vec![("status".into(), Value::Str("feedback_rejected".into()))])); std::process::exit(2); }
            }
            let (status, _) = flush(&dir, endpoint.as_deref(), token.as_deref(), &allowed, &patterns);
            emit(&Value::Map(vec![
                ("status".into(), Value::Str(if status == "accepted" { "sent".into() } else { "queued".into() })),
                ("flush_status".into(), Value::Str(status)),
            ]));
        }
        _ => std::process::exit(2),
    }
}
