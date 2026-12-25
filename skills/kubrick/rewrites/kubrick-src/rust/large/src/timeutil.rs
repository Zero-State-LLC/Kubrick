use chrono::{SecondsFormat, Utc};

pub fn utc_timestamp() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false)
}

pub fn utc_stamp_compact() -> String {
    Utc::now().format("%Y%m%d-%H%M%S").to_string()
}
