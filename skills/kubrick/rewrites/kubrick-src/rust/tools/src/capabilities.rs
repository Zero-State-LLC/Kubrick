use crate::io::{load_structured, skill_root};
use crate::value::{as_number, Value};
use std::path::PathBuf;

pub fn normalize_provider(provider: &str) -> String {
    let name = provider.trim().to_ascii_lowercase();
    if name.is_empty() {
        "generic".into()
    } else {
        name
    }
}

pub fn capabilities_for(provider: &str) -> Value {
    let name = normalize_provider(provider);
    let mut caps = match name.as_str() {
        "generic" => obj(&[
            ("image", Value::Bool(true)),
            ("video", Value::Bool(true)),
            ("max_duration_seconds", Value::Float(16.0)),
            ("camera_motion", Value::Bool(true)),
            ("dialogue_audio", Value::Bool(false)),
            ("multi_shot", Value::Bool(true)),
            ("physics_hints", Value::Bool(true)),
            ("identity_lock", Value::Bool(true)),
            ("negative_prompt_effective", Value::Bool(true)),
        ]),
        "flux" | "sd3" | "midjourney" => obj(&[
            ("image", Value::Bool(true)),
            ("video", Value::Bool(false)),
            ("max_duration_seconds", Value::Float(0.0)),
            ("camera_motion", Value::Bool(false)),
            ("dialogue_audio", Value::Bool(false)),
            ("multi_shot", Value::Bool(false)),
            ("physics_hints", Value::Bool(false)),
            ("identity_lock", Value::Bool(true)),
            ("negative_prompt_effective", Value::Bool(true)),
        ]),
        "grok-imagine" => obj(&[
            ("image", Value::Bool(true)),
            ("video", Value::Bool(true)),
            ("max_duration_seconds", Value::Float(8.0)),
            ("camera_motion", Value::Bool(true)),
            ("dialogue_audio", Value::Bool(false)),
            ("multi_shot", Value::Bool(false)),
            ("physics_hints", Value::Bool(true)),
            ("identity_lock", Value::Bool(true)),
            ("negative_prompt_effective", Value::Bool(true)),
        ]),
        "keyframe" => obj(&[
            ("image", Value::Bool(true)),
            ("video", Value::Bool(true)),
            ("min_duration_seconds", Value::Float(4.0)),
            ("max_duration_seconds", Value::Float(30.0)),
            ("duration_integer", Value::Bool(true)),
            ("camera_motion", Value::Bool(true)),
            ("dialogue_audio", Value::Bool(true)),
            ("multi_shot", Value::Bool(true)),
            ("physics_hints", Value::Bool(true)),
            ("identity_lock", Value::Bool(true)),
            ("is_multi_shot_single_clip", Value::Bool(true)),
            ("short_beat_threshold_seconds", Value::Float(2.0)),
            ("start_frame_hold_seconds", Value::Float(1.6)),
            ("negative_prompt_effective", Value::Bool(false)),
        ]),
        _ => obj(&[
            ("image", Value::Bool(true)),
            ("video", Value::Bool(false)),
            ("max_duration_seconds", Value::Float(0.0)),
            ("camera_motion", Value::Bool(false)),
            ("dialogue_audio", Value::Bool(false)),
            ("multi_shot", Value::Bool(false)),
            ("physics_hints", Value::Bool(false)),
            ("identity_lock", Value::Bool(true)),
            ("negative_prompt_effective", Value::Bool(false)),
            ("unknown_provider", Value::Bool(true)),
        ]),
    };
    merge_model_overlay(&name, &mut caps);
    caps
}

fn obj(pairs: &[(&str, Value)]) -> Value {
    let mut v = Value::object();
    for (k, val) in pairs {
        v.set(k, val.clone());
    }
    v
}

fn merge_model_overlay(provider: &str, caps: &mut Value) {
    let path = skill_root().join("assets/models/capabilities.yaml");
    if !path.is_file() {
        return;
    }
    let Ok(loaded) = load_structured(path.to_str().unwrap()) else {
        return;
    };
    let Some(record) = loaded
        .get("providers")
        .and_then(|p| p.get(provider))
        .cloned()
    else {
        return;
    };
    let model = record
        .get("default_model")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let Some(spec) = record.get("models").and_then(|m| m.get(model)) else {
        return;
    };
    if let Some(Value::Array(blocks)) = spec.get("blocks") {
        let mut ordered: Vec<&Value> = Vec::new();
        for source in ["vendor_claim", "observed"] {
            for block in blocks {
                let mode = block.get("input_mode").and_then(|v| v.as_str()).unwrap_or("");
                if !mode.is_empty() {
                    continue;
                }
                if block.get("source").and_then(|v| v.as_str()) == Some(source) {
                    ordered.push(block);
                }
            }
        }
        for block in ordered {
            if let Some(items) = block.as_object() {
                for (k, v) in items {
                    if ["source", "verified_on", "input_mode", "max_references", "native_audio"]
                        .contains(&k.as_str())
                    {
                        continue;
                    }
                    if caps.has(k) {
                        caps.set(k, v.clone());
                    }
                }
            }
        }
    }
}

pub fn pricing_for(provider: &str) -> Option<Value> {
    let path = skill_root().join("assets/models/capabilities.yaml");
    let loaded = load_structured(path.to_str()?).ok()?;
    let record = loaded.get("providers")?.get(&normalize_provider(provider))?;
    record.get("pricing").cloned()
}

pub fn billed_credits(seconds: f64, rate: f64) -> f64 {
    let path = skill_root().join("assets/models/capabilities.yaml");
    if let Ok(loaded) = load_structured(path.to_str().unwrap_or("")) {
        if let Some(billing) = loaded
            .get("providers")
            .and_then(|p| p.get("keyframe"))
            .and_then(|k| k.get("models"))
            .and_then(|m| m.get("seedance-2.5"))
            .and_then(|s| s.get("limits"))
            .and_then(|l| l.get("billing"))
        {
            if seconds.fract() == 0.0 {
                let key = format!("{}", seconds as i64);
                if let Some(price) = as_number(billing.get(&key)) {
                    return price;
                }
            }
        }
    }
    seconds * rate
}

pub fn generation_seconds(planned: f64, chained: bool, exit_open: bool, provider: &str) -> (f64, f64) {
    let caps = capabilities_for(provider);
    let hold = if chained && !exit_open {
        positive_bound(&caps, "start_frame_hold_seconds")
    } else {
        0.0
    };
    let floor = positive_bound(&caps, "min_duration_seconds");
    let mut generated = round4((planned + hold).max(floor));
    if caps.get("duration_integer").and_then(|v| v.as_bool()) == Some(true) {
        generated = (generated - 1e-9).ceil();
    }
    (generated, hold)
}

fn positive_bound(caps: &Value, key: &str) -> f64 {
    match as_number(caps.get(key)) {
        Some(n) if n > 0.0 => n,
        _ => 0.0,
    }
}

pub fn round4(n: f64) -> f64 {
    (n * 10000.0).round() / 10000.0
}

pub fn whole_number(value: f64) -> Value {
    let rounded = round4(value);
    if rounded.fract() == 0.0 {
        Value::Int(rounded as i64)
    } else {
        Value::Float(rounded)
    }
}

#[allow(dead_code)]
fn _p() -> PathBuf {
    skill_root()
}
