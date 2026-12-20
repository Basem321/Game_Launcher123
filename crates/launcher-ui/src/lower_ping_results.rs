//! Owner-run Lower the Ping! measurement records (`lower_ping_results.json`).
//! This file is only appended when the owner explicitly invokes a
//! measurement command or runs the A/B script; no test or status command
//! creates it automatically. Existing records are preserved and corrupt
//! content is never reset.

use radial_network_path::remote::MeasureReport;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_RECORDS: usize = 256;
pub const MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultRecord {
    pub recorded_at_unix_ms: u64,
    pub source: String,
    pub relay_host: String,
    pub target: String,
    pub samples_per_path: usize,
    pub direct: Value,
    pub relay: Value,
    pub relay_minus_direct_mean_ms: Option<f64>,
    pub relay_minus_direct_p95_ms: Option<f64>,
    pub note: String,
}

pub fn results_path(data_dir: &Path) -> PathBuf {
    data_dir.join(crate::lower_ping_remote_store::RESULTS_FILE)
}

fn load_records(data_dir: &Path) -> Result<Vec<ResultRecord>, String> {
    let raw = match fs::read_to_string(results_path(data_dir)) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err("lower_ping_results.json could not be read".to_owned()),
    };
    if raw.len() > MAX_BYTES {
        return Err("lower_ping_results.json is too large and was not reset".to_owned());
    }
    let value: Value = serde_json::from_str(&raw)
        .map_err(|_| "lower_ping_results.json is corrupt and was not reset".to_owned())?;
    if value.get("schema_version").and_then(Value::as_u64) != Some(u64::from(SCHEMA_VERSION)) {
        return Err("lower_ping_results.json schema_version is unsupported".to_owned());
    }
    let records = value
        .get("results")
        .cloned()
        .ok_or_else(|| "lower_ping_results.json is corrupt and was not reset".to_owned())?;
    serde_json::from_value(records)
        .map_err(|_| "lower_ping_results.json is corrupt and was not reset".to_owned())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(1)
}

pub fn record_measurement_in(
    data_dir: &Path,
    source: &str,
    relay_host: &str,
    target: &str,
    report: &MeasureReport,
) -> Result<ResultRecord, String> {
    if !valid_text(source, 64) || !valid_text(relay_host, 253) || !valid_text(target, 300) {
        return Err("measurement metadata is invalid".to_owned());
    }
    let mut records = load_records(data_dir)?;
    if records.len() >= MAX_RECORDS {
        records.remove(0);
    }
    let record = ResultRecord {
        recorded_at_unix_ms: now_ms(),
        source: source.to_owned(),
        relay_host: relay_host.to_owned(),
        target: target.to_owned(),
        samples_per_path: report.samples_per_path,
        direct: serde_json::to_value(&report.direct).map_err(|e| e.to_string())?,
        relay: serde_json::to_value(&report.relay).map_err(|e| e.to_string())?,
        relay_minus_direct_mean_ms: report.relay_minus_direct_mean_ms,
        relay_minus_direct_p95_ms: report.relay_minus_direct_p95_ms,
        note: report.note.clone(),
    };
    records.push(record.clone());
    let value = json!({
        "schema_version": SCHEMA_VERSION,
        "results": records,
    });
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    if text.len() > MAX_BYTES {
        return Err("lower_ping_results.json would exceed its size limit".to_owned());
    }
    crate::json_store::write_atomic(&results_path(data_dir), text.as_bytes())?;
    Ok(record)
}

fn valid_text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

/// Read-only summary for status; a missing file reports zero records and
/// a corrupt file reports an error without ever being rewritten.
pub fn latest_summary_in(data_dir: &Path) -> Result<Value, String> {
    let records = load_records(data_dir)?;
    Ok(json!({
        "count": records.len(),
        "latest": records.last(),
        "note": "Owner-run measurement records only; no ping improvement is claimed until these exist.",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use radial_network_path::remote::{compute_stats, MEASURE_NOTE};
    use std::path::PathBuf;

    fn report() -> MeasureReport {
        MeasureReport {
            samples_per_path: 100,
            direct: compute_stats(100, &[20.0; 100]),
            relay: compute_stats(100, &[10.0; 100]),
            relay_minus_direct_mean_ms: Some(-10.0),
            relay_minus_direct_p95_ms: Some(-10.0),
            note: MEASURE_NOTE.to_owned(),
        }
    }

    #[test]
    fn missing_results_are_not_created_and_records_append_validate() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/lower-ping-results");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let summary = latest_summary_in(&dir).unwrap();
        assert_eq!(summary["count"], 0);
        assert!(!results_path(&dir).exists());

        let first = record_measurement_in(
            &dir,
            "launcher_remote_measure",
            "relay.example.com",
            "203.0.113.5:27015",
            &report(),
        )
        .unwrap();
        assert_eq!(first.relay_minus_direct_mean_ms, Some(-10.0));
        record_measurement_in(
            &dir,
            "owner_script",
            "relay.example.com",
            "203.0.113.5:27015",
            &report(),
        )
        .unwrap();
        let summary = latest_summary_in(&dir).unwrap();
        assert_eq!(summary["count"], 2);
        assert!(summary
            .to_string()
            .contains("no ping improvement is claimed"));
        assert!(record_measurement_in(&dir, "bad\nsource", "h", "t:1", &report()).is_err());

        fs::write(results_path(&dir), b"{corrupt").unwrap();
        assert!(latest_summary_in(&dir).is_err());
        assert_eq!(fs::read(results_path(&dir)).unwrap(), b"{corrupt");
        let _ = fs::remove_dir_all(&dir);
    }
}
