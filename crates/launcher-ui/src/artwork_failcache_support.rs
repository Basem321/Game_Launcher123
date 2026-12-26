//! Test-only timing/record helpers split out of `artwork_failcache.rs`
//! to keep that file under the 299-line source limit.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn write_fail_record(dir: &Path, stem: &str, had_sgdb_key: bool) {
    let record = serde_json::json!({
        "atMs": now_ms(),
        "gen": super::artwork_config_revision(),
        "hadSgdbKey": had_sgdb_key,
    });
    let _ = std::fs::write(dir.join(format!("{stem}.fail.json")), record.to_string());
}
