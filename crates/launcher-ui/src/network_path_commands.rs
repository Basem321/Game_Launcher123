//! Read-only Tauri diagnostics for local network adapters. No command
//! mutates adapters, routes, DNS, firewall, or game processes, and no
//! relay, simulation, or traffic steering exists.

use crate::features::FeaturesConfig;
use crate::launcher_settings::data_dir;
use radial_network_path::adapters::{enumerate_adapters, AdapterSnapshot};
use serde_json::{json, Value};
use std::path::Path;

pub const BOUNDARY_NOTE: &str = "Read-only diagnostics only: no packet interception, kernel driver, remote relay, route, DNS, firewall, adapter reset, game-process access, or game-launch change. No traffic is steered and no ping improvement is claimed.";

pub(crate) fn feature_enabled() -> bool {
    FeaturesConfig::load_from(&FeaturesConfig::default_path()).network_path_engine
}

pub(crate) async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("network path task failed: {error}"))?
}

pub(crate) fn status_payload(data_dir: &Path, feature_enabled: bool) -> Value {
    json!({
        "feature_enabled": feature_enabled,
        "boundary": BOUNDARY_NOTE,
        "query_mode": "read_only",
        "legacy_files": {
            "network_path_json": data_dir.join("network_path.json").is_file(),
            "network_path_secrets_json": data_dir.join("network_path_secrets.json").is_file(),
            "network_path_routes_json": data_dir.join("network_path_routes.json").is_file(),
        },
    })
}

/// Read-only local RTT/jitter/loss probe status. The launcher never sends
/// probe traffic; RadialGuard owns local RTT sampling while it runs.
pub(crate) fn probe_status() -> Value {
    json!({
        "status": "not_run",
        "available": false,
        "rtt_ms": Value::Null,
        "jitter_ms": Value::Null,
        "loss_percent": Value::Null,
        "note": "Read-only status only: the launcher never sends RTT/jitter/loss probes. RadialGuard samples gateway/internet/game RTT locally while the service is running.",
    })
}

pub(crate) fn diagnostics_payload(feature_enabled: bool, snapshot: AdapterSnapshot) -> Value {
    let adapter_count = snapshot.adapters.len();
    let oper_up_count = snapshot.adapters.iter().filter(|a| a.oper_up).count();
    let tunnel_like_count = snapshot.adapters.iter().filter(|a| a.tunnel_like).count();
    let address_count: usize = snapshot.adapters.iter().map(|a| a.addresses.len()).sum();
    let warnings = radial_network_path::adapters::local_warnings(&snapshot.adapters);
    json!({
        "feature_enabled": feature_enabled,
        "boundary": BOUNDARY_NOTE,
        "read_only": snapshot.read_only,
        "adapters": snapshot,
        "warnings": warnings,
        "probe_status": probe_status(),
        "summary": {
            "adapter_count": adapter_count,
            "oper_up_count": oper_up_count,
            "tunnel_like_count": tunnel_like_count,
            "address_count": address_count,
        },
    })
}

#[tauri::command]
pub async fn network_path_status() -> Result<Value, String> {
    run_blocking(|| Ok(status_payload(&data_dir(), feature_enabled()))).await
}

#[tauri::command]
pub async fn network_path_list_adapters() -> Result<AdapterSnapshot, String> {
    run_blocking(|| enumerate_adapters().map_err(|error| error.to_string())).await
}

#[tauri::command]
pub async fn network_path_diagnostics() -> Result<Value, String> {
    run_blocking(|| {
        let snapshot = enumerate_adapters().map_err(|error| error.to_string())?;
        Ok(diagnostics_payload(feature_enabled(), snapshot))
    })
    .await
}

#[cfg(test)]
#[path = "network_path_commands_tests.rs"]
mod tests;
