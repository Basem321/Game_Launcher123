//! Validated Tauri commands for honest Local Anti-Spike status and per-game
//! anti-cheat warning consent. No command installs drivers, touches routes,
//! relays traffic, or opens game processes.

use crate::features::FeaturesConfig;
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::lower_ping_consent::{self, GameConsentStatus};
use serde_json::{json, Value};

pub const LOCAL_STATUS_NOTE: &str = "Local Anti-Spike Mode: a local switch only. No kernel driver, packet interception, remote relay, VPS, route change, or traffic simulation is used, and no base ISP or server ping improvement is claimed. Guard (when running) may reduce local spikes caused by background processes on the same PC.";

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("lower ping task failed: {error}"))?
}

fn local_diagnostics(guard_running: bool) -> Value {
    let (warnings, adapters_available) = match radial_network_path::adapters::enumerate_adapters() {
        Ok(snapshot) => (
            radial_network_path::adapters::local_warnings(&snapshot.adapters),
            true,
        ),
        Err(_) => (
            vec!["Local adapter diagnostics are unavailable on this system.".to_owned()],
            false,
        ),
    };
    json!({
        "readOnly": true,
        "adaptersAvailable": adapters_available,
        "warnings": warnings,
        "probeStatus": crate::network_path_commands::probe_status(),
        "guardRunning": guard_running,
    })
}

pub(crate) fn local_status_sync(
    unique_id: Option<String>,
    exe_path: Option<String>,
) -> Result<Value, String> {
    let guard_running = crate::guard_probe::guard_service_running();
    let diagnostics = local_diagnostics(guard_running);
    let dir = data_dir();
    let _guard = crate::settings_tx::lock_settings_transaction()?;
    let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
    let settings = LauncherSettings::load(&dir);
    let game_consent: Option<GameConsentStatus> = if unique_id.is_some() || exe_path.is_some() {
        Some(lower_ping_consent::game_status_in(
            &dir,
            unique_id.as_deref().unwrap_or(""),
            exe_path.as_deref().unwrap_or(""),
        )?)
    } else {
        None
    };
    let blocked_by_anti_cheat = game_consent
        .as_ref()
        .is_some_and(|status| status.consent_required && !status.consented);
    let degraded = settings.lower_ping_enabled && !features.network_path_engine;
    Ok(json!({
        "lowerPingEnabled": settings.lower_ping_enabled,
        "networkPathEngine": features.network_path_engine,
        "guardRunning": guard_running,
        "degraded": degraded,
        "blockedByAntiCheat": blocked_by_anti_cheat,
        "gameConsent": game_consent,
        "mode": "local_anti_spike",
        "note": LOCAL_STATUS_NOTE,
        "localDiagnostics": diagnostics,
    }))
}

#[tauri::command]
pub async fn lower_ping_local_status(
    unique_id: Option<String>,
    exe_path: Option<String>,
) -> Result<Value, String> {
    blocking(move || local_status_sync(unique_id, exe_path)).await
}

#[tauri::command]
pub async fn lower_ping_anti_cheat_status(
    unique_id: String,
    exe_path: String,
) -> Result<GameConsentStatus, String> {
    blocking(move || lower_ping_consent::game_status_in(&data_dir(), &unique_id, &exe_path)).await
}

#[tauri::command]
pub async fn lower_ping_set_game_consent(
    unique_id: String,
    exe_path: String,
    allowed: bool,
    acknowledged: bool,
    acknowledged_providers: Vec<String>,
) -> Result<GameConsentStatus, String> {
    blocking(move || {
        let dir = data_dir();
        let _guard = crate::settings_tx::lock_settings_transaction()?;
        lower_ping_consent::set_game_consent_in(
            &dir,
            &unique_id,
            &exe_path,
            allowed,
            acknowledged,
            &acknowledged_providers,
        )
    })
    .await
}
