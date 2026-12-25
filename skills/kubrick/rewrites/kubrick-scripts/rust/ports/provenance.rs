include!("../common.rs");

fn list_or_empty(v: Option<&Value>) -> Value {
    match v {
        Some(Value::List(items)) => Value::List(items.clone()),
        _ => Value::List(vec![]),
    }
}

fn utc_now_iso() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let micros = now.subsec_micros();
    let days = secs.div_euclid(86400);
    let tod = secs.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    let hour = tod / 3600;
    let min = (tod % 3600) / 60;
    let sec = tod % 60;
    if micros == 0 {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}+00:00")
    } else {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{micros:06}+00:00")
    }
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn main() {
    let args = args();
    if args.len() == 1 {
        return;
    }
    let call = flag_value(&args, "--call").unwrap_or_default();
    let raw = flag_value(&args, "--json").unwrap_or_else(|| "{}".into());
    let payload = parse_json(&raw).unwrap_or(Value::Map(vec![]));
    match call.as_str() {
        "provenance_bucket" => {
            let out = Value::Map(vec![
                ("observed".into(), list_or_empty(payload.get("observed"))),
                ("inferred".into(), list_or_empty(payload.get("inferred"))),
                ("speculative".into(), list_or_empty(payload.get("speculative"))),
                ("external_authoritative".into(), list_or_empty(payload.get("external_authoritative"))),
            ]);
            println!("{}", dumps_indent2(&out));
        }
        "claim" => {
            let label = {
                let l = payload.get_str("label");
                if l.is_empty() { "observed".into() } else { l }
            };
            let allowed = ["observed", "inferred", "speculative", "external_authoritative"];
            if !allowed.contains(&label.as_str()) {
                eprintln!("unknown provenance label: {label}");
                std::process::exit(1);
            }
            let out = Value::Map(vec![
                ("claim_id".into(), Value::Str(payload.get_str("claim_id"))),
                ("text".into(), Value::Str(payload.get_str("text"))),
                ("label".into(), Value::Str(label)),
                ("evidence_refs".into(), list_or_empty(payload.get("evidence_refs"))),
            ]);
            println!("{}", dumps_indent2(&out));
        }
        "utc_timestamp" => {
            println!("{}", utc_now_iso());
        }
        _ => {}
    }
}
