// Board image gate and board QC live in their binaries; this module holds shared helpers.
use crate::value::Value;

pub fn opt_out_requested(reason: Option<&str>) -> (bool, String, String) {
    if let Some(r) = reason {
        return (true, r.trim().to_string(), "flag".into());
    }
    if let Ok(raw) = std::env::var("KUBRICK_BOARD_IMAGE_OPT_OUT") {
        if !raw.trim().is_empty() {
            return (true, raw.trim().to_string(), "env".into());
        }
    }
    (false, String::new(), String::new())
}

pub fn log_opt_out(record: &Value) {
    eprintln!(
        "BOARD_IMAGE_OPT_OUT {}",
        crate::json::dumps(record, 0, true, false, true)
    );
}
