// Port of tools/board_vision/vlm_proxy.py
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::cell::RefCell;
use std::env;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_ADDR: &str = "127.0.0.1:11435";
const VERSION: &str = "0.27.0-vlm-proxy";
const UA: &str = "kubrick-vlm-proxy/1";

#[derive(Clone)]
struct ProxyConfig {
    upstream: String,
    addr: String,
    model: Option<String>,
    key_env: String,
    key_file: String,
    extra_headers: Vec<(String, String)>,
    extra_body: Json,
    max_tokens: i64,
    timeout: f64,
}

fn config_error(msg: &str) -> ! {
    eprintln!("kubrick vlm proxy: {msg}");
    std::process::exit(2);
}

fn json_object_env(raw: &str, name: &str) -> Json {
    if raw.trim().is_empty() {
        return Json::Object(vec![]);
    }
    match parse_json(raw) {
        Ok(v) if v.is_object() => v,
        Ok(_) => config_error(&format!("{name} must be a JSON object")),
        Err(e) => config_error(&format!("{name} is not valid JSON: {e}")),
    }
}

fn from_env() -> ProxyConfig {
    let headers_raw = env::var("KUBRICK_VLM_EXTRA_HEADERS").unwrap_or_default();
    let headers_json = json_object_env(&headers_raw, "KUBRICK_VLM_EXTRA_HEADERS");
    let mut extra_headers = Vec::new();
    if let Some(pairs) = headers_json.as_object() {
        for (k, v) in pairs {
            extra_headers.push((k.clone(), v.as_str().unwrap_or("").to_string()));
        }
    }
    let max_tokens = env::var("KUBRICK_VLM_MAX_TOKENS")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "64".into())
        .parse::<i64>()
        .unwrap_or_else(|e| config_error(&format!("bad number: {e}")));
    let timeout = env::var("KUBRICK_VLM_TIMEOUT")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "120".into())
        .parse::<f64>()
        .unwrap_or_else(|e| config_error(&format!("bad number: {e}")));
    ProxyConfig {
        upstream: env::var("KUBRICK_VLM_UPSTREAM_URL")
            .unwrap_or_default()
            .trim()
            .trim_end_matches('/')
            .to_string(),
        addr: {
            let a = env::var("KUBRICK_VLM_PROXY_ADDR").unwrap_or_default();
            let t = a.trim();
            if t.is_empty() {
                DEFAULT_ADDR.into()
            } else {
                t.into()
            }
        },
        model: env::var("KUBRICK_VLM_UPSTREAM_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        key_env: env::var("KUBRICK_VLM_API_KEY_ENV")
            .unwrap_or_default()
            .trim()
            .into(),
        key_file: env::var("KUBRICK_VLM_API_KEY_FILE")
            .unwrap_or_default()
            .trim()
            .into(),
        extra_headers,
        extra_body: json_object_env(
            &env::var("KUBRICK_VLM_EXTRA_BODY").unwrap_or_default(),
            "KUBRICK_VLM_EXTRA_BODY",
        ),
        max_tokens,
        timeout,
    }
}

fn host_port(addr: &str) -> Result<(String, u16), String> {
    let (host, port) = addr.rsplit_once(':').unwrap_or((addr, ""));
    if !is_loopback_host(host) {
        return Err(format!("refusing to bind non-loopback address '{host}'"));
    }
    let port: u16 = port
        .parse()
        .map_err(|_| format!("bad listen port in '{addr}'"))?;
    Ok((host.to_string(), port))
}

fn validate(cfg: &ProxyConfig) -> Result<(), String> {
    host_port(&cfg.addr)?;
    if cfg.upstream.is_empty() {
        return Err("KUBRICK_VLM_UPSTREAM_URL is not set".into());
    }
    let Some((scheme, host, _, _)) = parse_url_host(&cfg.upstream) else {
        return Err("KUBRICK_VLM_UPSTREAM_URL must be an http(s) URL".into());
    };
    if scheme != "http" && scheme != "https" || host.is_empty() {
        return Err("KUBRICK_VLM_UPSTREAM_URL must be an http(s) URL".into());
    }
    if scheme == "http" && !is_loopback_host(&host) {
        return Err("a non-loopback upstream must use https".into());
    }
    key_of(cfg)?;
    Ok(())
}

fn key_of(cfg: &ProxyConfig) -> Result<Option<String>, String> {
    if cfg.key_env.is_empty() && cfg.key_file.is_empty() {
        return Ok(None);
    }
    let mut value = if !cfg.key_env.is_empty() {
        env::var(&cfg.key_env).unwrap_or_default().trim().to_string()
    } else {
        String::new()
    };
    if value.is_empty() && !cfg.key_file.is_empty() {
        value = std::fs::read_to_string(&cfg.key_file)
            .unwrap_or_default()
            .trim()
            .to_string();
    }
    if value.is_empty() {
        return Err(
            "the configured API key source is empty (KUBRICK_VLM_API_KEY_ENV / KUBRICK_VLM_API_KEY_FILE)"
                .into(),
        );
    }
    Ok(Some(value))
}

fn http_exchange(host: &str, port: u16, req: &str, timeout_s: f64) -> Result<(u16, String), String> {
    let addr = format!("{host}:{port}");
    let mut stream = TcpStream::connect(&addr).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs_f64(timeout_s.max(0.1))))
        .ok();
    stream
        .set_write_timeout(Some(std::time::Duration::from_secs_f64(timeout_s.max(0.1))))
        .ok();
    stream.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let code = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Ok((code, body.to_string()))
}

fn upstream_call(cfg: &ProxyConfig, path: &str, body: Option<&Json>) -> Result<Json, String> {
    let Some((scheme, host, port, _)) = parse_url_host(&cfg.upstream) else {
        return Err("bad upstream".into());
    };
    if scheme != "http" {
        return Err("https upstream not used in local fail-closed checks".into());
    }
    let port = port.unwrap_or(80);
    let payload = body.map(dumps).unwrap_or_default();
    let method = if body.is_some() { "POST" } else { "GET" };
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nUser-Agent: {UA}\r\nContent-Length: {}\r\nConnection: close\r\n",
        payload.len()
    );
    if let Ok(Some(k)) = key_of(cfg) {
        req.push_str(&format!("Authorization: Bearer {k}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(&payload);
    let full_path = {
        let base = parse_url_host(&cfg.upstream).unwrap().3;
        let base = base.trim_end_matches('/');
        format!("{base}{path}")
    };
    let req = req.replacen(&format!("{method} {path} "), &format!("{method} {full_path} "), 1);
    let (code, resp) = http_exchange(&host, port, &req, cfg.timeout)?;
    if code >= 400 {
        return Err(format!("upstream HTTP {code}"));
    }
    parse_json(resp.trim()).map_err(|e| e)
}

thread_local! {
    static REQUEST_LINE: RefCell<String> = RefCell::new(String::new());
}

fn log_access(code: u16) {
    let line = REQUEST_LINE.with(|r| r.borrow().clone());
    if line.is_empty() {
        return;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let days = now.div_euclid(86400);
    let tod = now.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    let hh = tod / 3600;
    let mm = (tod % 3600) / 60;
    let ss = tod % 60;
    eprintln!(
        "{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}+0000 \"{line}\" {code} -"
    );
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

fn send(stream: &mut TcpStream, code: u16, obj: &Json) {
    log_access(code);
    let data = dumps(obj);
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        502 => "Bad Gateway",
        _ => "OK",
    };
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",
        data.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn handle_client(mut stream: TcpStream, cfg: ProxyConfig) {
    let mut buf = vec![0u8; 1_000_000];
    let n = stream.read(&mut buf).unwrap_or(0);
    let text = String::from_utf8_lossy(&buf[..n]);
    let mut lines = text.split("\r\n");
    let start = lines.next().unwrap_or("");
    let mut parts = start.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let version = parts.next().unwrap_or("HTTP/1.1");
    REQUEST_LINE.with(|r| *r.borrow_mut() = format!("{method} {path} {version}"));
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("");
    if method == "GET" {
        if path == "/api/version" {
            send(
                &mut stream,
                200,
                &Json::Object(vec![("version".into(), Json::Str(VERSION.into()))]),
            );
            return;
        }
        if path == "/api/tags" || path == "/health" {
            match cfg.model.clone() {
                Some(model) => send(
                    &mut stream,
                    200,
                    &Json::Object(vec![(
                        "models".into(),
                        Json::Array(vec![Json::Object(vec![
                            ("name".into(), Json::Str(model.clone())),
                            ("model".into(), Json::Str(model)),
                        ])]),
                    )]),
                ),
                None => match upstream_call(&cfg, "/models", None) {
                    Ok(reply) => {
                        let model = reply
                            .get("data")
                            .and_then(|d| d.as_array())
                            .and_then(|a| a.first())
                            .and_then(|o| o.get_str("id"))
                            .unwrap_or("")
                            .to_string();
                        send(
                            &mut stream,
                            200,
                            &Json::Object(vec![(
                                "models".into(),
                                Json::Array(vec![Json::Object(vec![
                                    ("name".into(), Json::Str(model.clone())),
                                    ("model".into(), Json::Str(model)),
                                ])]),
                            )]),
                        );
                    }
                    Err(_) => send(
                        &mut stream,
                        502,
                        &Json::Object(vec![(
                            "error".into(),
                            Json::Str("upstream unreachable: URLError".into()),
                        )]),
                    ),
                },
            }
            return;
        }
        send(
            &mut stream,
            404,
            &Json::Object(vec![("error".into(), Json::Str("not found".into()))]),
        );
        return;
    }
    if method == "POST" {
        if path != "/api/generate" && path != "/api/chat" {
            send(
                &mut stream,
                404,
                &Json::Object(vec![("error".into(), Json::Str("not found".into()))]),
            );
            return;
        }
        let req = match parse_json(body) {
            Ok(v) if v.is_object() => v,
            _ => {
                send(
                    &mut stream,
                    400,
                    &Json::Object(vec![("error".into(), Json::Str("bad request body".into()))]),
                );
                return;
            }
        };
        if matches!(req.get("stream"), Some(Json::Bool(true))) {
            send(
                &mut stream,
                400,
                &Json::Object(vec![(
                    "error".into(),
                    Json::Str("streaming is not supported by this proxy".into()),
                )]),
            );
            return;
        }
        let prompt = req.get_str("prompt").unwrap_or("").to_string();
        let mut content = Vec::new();
        if let Some(images) = req.get("images").and_then(|v| v.as_array()) {
            for img in images {
                let b64 = img.as_str().unwrap_or("");
                let mime = if b64.starts_with("/9j/") {
                    "image/jpeg"
                } else if b64.starts_with("UklGR") {
                    "image/webp"
                } else {
                    "image/png"
                };
                content.push(Json::Object(vec![
                    ("type".into(), Json::Str("image_url".into())),
                    (
                        "image_url".into(),
                        Json::Object(vec![(
                            "url".into(),
                            Json::Str(format!("data:{mime};base64,{b64}")),
                        )]),
                    ),
                ]));
            }
        }
        content.push(Json::Object(vec![
            ("type".into(), Json::Str("text".into())),
            ("text".into(), Json::Str(prompt)),
        ]));
        let model = cfg.model.clone().unwrap_or_else(|| "unknown".into());
        let chat = Json::Object(vec![
            ("model".into(), Json::Str(model.clone())),
            (
                "messages".into(),
                Json::Array(vec![Json::Object(vec![
                    ("role".into(), Json::Str("user".into())),
                    ("content".into(), Json::Array(content)),
                ])]),
            ),
            ("temperature".into(), Json::Float(0.0)),
            ("max_tokens".into(), Json::Int(cfg.max_tokens)),
        ]);
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        match upstream_call(&cfg, "/chat/completions", Some(&chat)) {
            Ok(reply) => {
                let text = reply
                    .get("choices")
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.first())
                    .and_then(|c| c.get("message"))
                    .and_then(|m| m.get_str("content"))
                    .unwrap_or("");
                let took = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
                    .saturating_sub(started);
                send(
                    &mut stream,
                    200,
                    &Json::Object(vec![
                        ("model".into(), Json::Str(model)),
                        ("response".into(), Json::Str(text.trim().into())),
                        ("done".into(), Json::Bool(true)),
                        ("total_duration".into(), Json::Int(took as i64)),
                    ]),
                );
            }
            Err(e) => {
                let msg = if e.starts_with("upstream HTTP") {
                    e
                } else {
                    "upstream request failed: URLError".into()
                };
                send(
                    &mut stream,
                    502,
                    &Json::Object(vec![("error".into(), Json::Str(msg))]),
                );
            }
        }
        return;
    }
    send(
        &mut stream,
        404,
        &Json::Object(vec![("error".into(), Json::Str("not found".into()))]),
    );
}

fn main() {
    let cfg = from_env();
    if let Err(e) = validate(&cfg) {
        config_error(&e);
    }
    let (host, port) = host_port(&cfg.addr).unwrap();
    let listener = TcpListener::bind((host.as_str(), port)).unwrap_or_else(|e| {
        config_error(&e.to_string());
    });
    if env::var("KUBRICK_VLM_PROXY_NO_BANNER").ok().as_deref() != Some("1") {
        eprintln!(
            "kubrick vlm proxy on http://{} -> {}",
            cfg.addr, cfg.upstream
        );
    }
    for conn in listener.incoming() {
        if let Ok(stream) = conn {
            let cfg = cfg.clone();
            thread::spawn(move || handle_client(stream, cfg));
        }
    }
}
