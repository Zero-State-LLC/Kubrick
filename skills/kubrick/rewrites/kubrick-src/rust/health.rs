// Port of tools/board_vision/health.py (fail-closed and config paths; live check not compared)
#[path = "kcommon.rs"]
mod kcommon;

use kcommon::*;
use std::env;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

fn red_png_b64() -> String {
    // Minimal valid 1x1 PNG is enough for fail-closed; judge encodes whatever it has.
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==".into()
}

fn judge_ask(url: &str) -> Result<String, String> {
    if url.trim().is_empty() {
        return Err("no local vision-language model is configured (KUBRICK_BOARD_VLM_URL)".into());
    }
    let Some((scheme, host, port, _)) = parse_url_host(url) else {
        return Err(
            "KUBRICK_BOARD_VLM_URL must be a loopback http(s) URL; remote judges are refused".into(),
        );
    };
    if scheme != "http" && scheme != "https" || !is_loopback_host(&host) {
        return Err(
            "KUBRICK_BOARD_VLM_URL must be a loopback http(s) URL; remote judges are refused".into(),
        );
    }
    if scheme != "http" {
        return Err("local judge request failed: https not used in fail-closed".into());
    }
    let port = port.unwrap_or(80);
    let body = dumps(&Json::Object(vec![
        ("model".into(), Json::Str("x".into())),
        (
            "prompt".into(),
            Json::Str("Answer only yes or no. Is this image mostly red?".into()),
        ),
        (
            "images".into(),
            Json::Array(vec![Json::Str(red_png_b64())]),
        ),
        ("stream".into(), Json::Bool(false)),
    ]));
    let req = format!(
        "POST /api/generate HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let addr = format!("{host}:{port}");
    let mut stream = TcpStream::connect_timeout(
        &addr.parse().map_err(|e| format!("{e}"))?,
        Duration::from_secs(2),
    )
    .map_err(|e| format!("local judge request failed: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("local judge request failed: {e}"))?;
    let mut buf = Vec::new();
    stream
        .read_to_end(&mut buf)
        .map_err(|e| format!("local judge request failed: {e}"))?;
    let text = String::from_utf8_lossy(&buf);
    let (head, resp) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let code: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if code != 200 {
        return Err(format!("local judge request failed: HTTP {code}"));
    }
    let reply = parse_json(resp.trim()).map_err(|_| "local judge response is not JSON".to_string())?;
    Ok(reply.get_str("response").unwrap_or("").to_string())
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn proxy_bin() -> String {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("vlm_proxy")))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "vlm_proxy".into())
}

fn fail_closed() -> Vec<(String, String)> {
    let mut results = Vec::new();
    let dead = free_port();
    let proxy_port = free_port();
    let addr = format!("127.0.0.1:{proxy_port}");
    let mut child = Command::new(proxy_bin())
        .env("KUBRICK_VLM_PROXY_ADDR", &addr)
        .env("KUBRICK_VLM_UPSTREAM_URL", format!("http://127.0.0.1:{dead}/v1"))
        .env("KUBRICK_VLM_UPSTREAM_MODEL", "dead-upstream")
        .env("KUBRICK_VLM_TIMEOUT", "5")
        .env("KUBRICK_VLM_API_KEY_ENV", "KUBRICK_VLM_HEALTH_DUMMY_KEY")
        .env("KUBRICK_VLM_HEALTH_DUMMY_KEY", "dummy-not-a-real-key")
        .env("KUBRICK_VLM_PROXY_NO_BANNER", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .ok();
    thread::sleep(Duration::from_millis(200));
    for (name, url) in [
        ("proxy_dead_upstream", format!("http://{addr}")),
        ("dead_loopback_url", format!("http://127.0.0.1:{dead}")),
        ("remote_url_refused", "http://192.0.2.10:11434".into()),
    ] {
        match judge_ask(&url) {
            Ok(answer) => results.push((name.into(), format!("FAIL: judge answered '{answer}'"))),
            Err(_) => results.push((name.into(), "PASS".into())),
        }
    }
    if let Some(child) = child.as_mut() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let cases = [
        (
            "proxy_refuses_public_bind",
            vec![
                ("KUBRICK_VLM_PROXY_ADDR", "0.0.0.0:11499"),
                ("KUBRICK_VLM_UPSTREAM_URL", "https://vision.invalid/v1"),
            ],
        ),
        (
            "proxy_refuses_missing_upstream",
            vec![("KUBRICK_VLM_PROXY_ADDR", "127.0.0.1:11499")],
        ),
        (
            "proxy_refuses_plain_http_remote",
            vec![
                ("KUBRICK_VLM_PROXY_ADDR", "127.0.0.1:11499"),
                ("KUBRICK_VLM_UPSTREAM_URL", "http://192.0.2.10/v1"),
            ],
        ),
        (
            "proxy_refuses_empty_key_source",
            vec![
                ("KUBRICK_VLM_PROXY_ADDR", "127.0.0.1:11499"),
                ("KUBRICK_VLM_UPSTREAM_URL", "https://vision.invalid/v1"),
                ("KUBRICK_VLM_API_KEY_ENV", "KUBRICK_VLM_HEALTH_UNSET_KEY"),
            ],
        ),
    ];
    for (name, envs) in cases {
        let mut cmd = Command::new(proxy_bin());
        cmd.env_clear();
        cmd.env("PATH", env::var("PATH").unwrap_or_default());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        cmd.stderr(Stdio::null());
        let status = cmd.status().ok();
        let code = status.and_then(|s| s.code()).unwrap_or(0);
        results.push((
            name.into(),
            if code == 2 {
                "PASS".into()
            } else {
                "FAIL: proxy started".into()
            },
        ));
    }
    results
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let mode = args.first().map(|s| s.as_str()).unwrap_or("check");
    if mode == "check" {
        let url = env::var("KUBRICK_BOARD_VLM_URL").unwrap_or_default();
        let model = env::var("KUBRICK_BOARD_VLM_MODEL").unwrap_or_else(|_| "qwen2.5vl:3b".into());
        match judge_ask(&url) {
            Err(reason) => {
                println!("ok: False");
                println!("judge: local-vlm:{model}");
                println!("url: {url}");
                println!("reason: {reason}");
                println!("FAIL");
                std::process::exit(1);
            }
            Ok(answer) => {
                let ok = answer.trim() == "yes" || answer.to_ascii_lowercase().starts_with("yes");
                println!("ok: {}", if ok { "True" } else { "False" });
                println!("judge: local-vlm:{model}");
                println!("url: {url}");
                println!("answer: {answer}");
                println!("{}", if ok { "PASS" } else { "FAIL" });
                std::process::exit(if ok { 0 } else { 1 });
            }
        }
    } else if mode == "fail-closed" {
        let results = fail_closed();
        let ok = results.iter().all(|(_, v)| v == "PASS");
        for (k, v) in &results {
            println!("{k}: {v}");
        }
        println!("ok: {}", if ok { "True" } else { "False" });
        println!("{}", if ok { "PASS" } else { "FAIL" });
        std::process::exit(if ok { 0 } else { 1 });
    } else {
        eprintln!("usage: health.py check|fail-closed");
        std::process::exit(2);
    }
}
