//! Launcher-side bridge to the elevated `lower-ping-helper` (Wintun IPv4 UDP
//! steering). Starting requires all opt-ins: lower_ping_enabled,
//! network_path_engine, lower_ping_remote, lower_ping_steering, a confirmed
//! relay peer, and anti-cheat consent for the launched game. Stop is never
//! gated so the helper can always restore its owned routes and exit.

use crate::features::FeaturesConfig;
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::lower_ping_remote_store as store;
use radial_network_path::remote::encode_key;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;

pub const HELPER_PIPE: &str = r"\\.\pipe\RadialLowerPingHelper";

#[derive(Debug, Clone, Deserialize)]
pub struct SteeringTarget {
    pub ip: String,
    pub port: u16,
}

pub fn helper_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("lower-ping-helper.exe")))
        .unwrap_or_else(|| PathBuf::from("lower-ping-helper.exe"))
}

pub fn wintun_dll_path() -> PathBuf {
    helper_path()
        .parent()
        .map(|dir| dir.join("wintun.dll"))
        .unwrap_or_else(|| PathBuf::from("wintun.dll"))
}

pub fn steering_available() -> bool {
    cfg!(windows) && helper_path().is_file() && wintun_dll_path().is_file()
}

/// Pure gating decision (steering requires RadialGuard running for game UDP endpoints).
pub fn can_start_steering(
    lower_ping_enabled: bool,
    features: &FeaturesConfig,
    peer_confirmed: bool,
    anti_cheat_allowed: bool,
    guard_running: bool,
) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("traffic steering requires Windows".into());
    }
    if !lower_ping_enabled {
        return Err("Lower the Ping! is off".into());
    }
    if !features.network_path_engine {
        return Err("network_path_engine is off".into());
    }
    if !features.lower_ping_remote {
        return Err("lower_ping_remote is off".into());
    }
    if !features.lower_ping_steering {
        return Err("lower_ping_steering is off".into());
    }
    if !guard_running {
        return Err("Guard service (RadialGuard) is not running; steering needs Guard".into());
    }
    if !peer_confirmed {
        return Err("relay peer is not imported and confirmed".into());
    }
    if !anti_cheat_allowed {
        return Err(
            "anti-cheat policy blocks steering for this game without explicit consent".into(),
        );
    }
    Ok(())
}

fn status_sync() -> Value {
    let dir = data_dir();
    let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
    let settings = LauncherSettings::load(&dir);
    let remote = store::load_remote_from(&dir).ok();
    let peer_ready = remote
        .as_ref()
        .and_then(|file| file.peer.as_ref())
        .is_some_and(|peer| peer.confirmed);
    let available = steering_available();
    let guard_running = crate::guard_probe::guard_service_running();
    let helper_status = if available {
        radial_steering::helper_support::request(HELPER_PIPE, r#"{"cmd":"status"}"#, 400)
            .ok()
            .and_then(|line| serde_json::from_str::<Value>(&line).ok())
    } else {
        None
    };
    let helper_active = helper_status
        .as_ref()
        .and_then(|s| s["active"].as_bool())
        .unwrap_or(false);
    let state = crate::guard_probe::steering_state(
        helper_active,
        guard_running,
        features.lower_ping_steering,
    );
    json!({
        "available": available,
        "featureEnabled": features.lower_ping_steering,
        "helperPresent": helper_path().is_file(),
        "wintunPresent": wintun_dll_path().is_file(),
        "peerReady": peer_ready,
        "guardRunning": guard_running,
        "active": helper_active,
        "state": state,
        "helper": helper_status,
        "scope": "IPv4 UDP only; IPv6 and TCP stay on the normal direct path",
        "note": if !available {
            "Steering helper or signed wintun.dll is not present next to the launcher; Lower the Ping! stays on the authenticated probe/measure path."
        } else if !guard_running {
            "Needs Guard: the RadialGuard service is not running, so steering has no game UDP endpoints to route. Direct routing stays in use."
        } else {
            "Steering helper is installed; it is started on demand only and fails open to direct routing."
        },
        "lowerPingEnabled": settings.lower_ping_enabled,
    })
}

#[tauri::command]
pub async fn lower_ping_steering_status() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(status_sync)
        .await
        .map_err(|error| format!("steering status task failed: {error}"))
}

#[cfg(windows)]
fn spawn_helper() -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let dir = data_dir();
    let exe = helper_path();
    let dll = wintun_dll_path();
    let args = format!(
        "--wintun \"{}\" --pipe {} --data-dir \"{}\" --launcher-pid {}",
        dll.display(),
        HELPER_PIPE,
        dir.display(),
        std::process::id()
    );
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(&args);
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            None,
            SW_HIDE,
        )
    };
    if result.0 as isize <= 32 {
        return Err("elevation was cancelled or the helper could not be started".into());
    }
    Ok(())
}

#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(not(windows))]
fn spawn_helper() -> Result<(), String> {
    Err("traffic steering requires Windows".into())
}

fn start_sync(
    unique_id: &str,
    exe_path: &str,
    targets: Vec<SteeringTarget>,
) -> Result<Value, String> {
    if targets.is_empty() || targets.len() > 16 {
        return Err("steering requires 1-16 target endpoints".into());
    }
    for target in &targets {
        if target.ip.parse::<std::net::Ipv4Addr>().is_err() || target.port == 0 {
            return Err("steering targets must be IPv4 host:port endpoints".into());
        }
    }
    let dir = data_dir();
    let (link, identity) = {
        let _guard = crate::settings_tx::lock_settings_transaction()?;
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        let settings = LauncherSettings::load(&dir);
        let file = store::load_remote_from(&dir)?;
        let peer_confirmed = file.peer.as_ref().is_some_and(|peer| peer.confirmed);
        let consent = crate::lower_ping_consent::game_status_in(&dir, unique_id, exe_path)?;
        let anti_cheat_allowed = !consent.consent_required || consent.consented;
        can_start_steering(
            settings.lower_ping_enabled,
            &features,
            peer_confirmed,
            anti_cheat_allowed,
            crate::guard_probe::guard_service_running(),
        )?;
        let (peer, link) = store::stored_peer_in(&dir)?
            .ok_or_else(|| "no relay link has been imported".to_owned())?;
        if !peer.confirmed {
            return Err("relay peer fingerprint has not been confirmed".into());
        }
        let identity = store::load_or_create_client_identity_in(&dir)?;
        (link, identity)
    };
    let secret = encode_key(&identity.secret_bytes());
    let request = json!({
        "cmd": "start",
        "relayHost": link.host,
        "relayPort": link.port,
        "serverKey": encode_key(&link.server_public_key),
        "clientSecret": secret,
        "targets": targets.iter().map(|t| json!({"ip": t.ip, "port": t.port})).collect::<Vec<_>>(),
    });
    // Start the helper elevated only if the pipe is not already answering.
    if radial_steering::helper_support::request(HELPER_PIPE, r#"{"cmd":"status"}"#, 150).is_err() {
        spawn_helper()?;
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    let line = radial_steering::helper_support::request(HELPER_PIPE, &request.to_string(), 4000)?;
    let response: Value =
        serde_json::from_str(&line).map_err(|_| "helper returned invalid JSON".to_owned())?;
    if response["started"].as_bool() == Some(true) {
        // Game-exit hook: poll the launched game by name (no process handles)
        // and ask the helper to stop and restore its journaled routes.
        crate::lower_ping_steering_watch::spawn_exit_watcher(exe_path.to_owned());
    }
    Ok(response)
}

#[tauri::command]
pub async fn lower_ping_steering_start(
    unique_id: String,
    exe_path: String,
    targets: Vec<SteeringTarget>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || start_sync(&unique_id, &exe_path, targets))
        .await
        .map_err(|error| format!("steering start task failed: {error}"))?
}

/// Ungated recovery: asks the helper to stop, restore owned routes and exit.
#[tauri::command]
pub async fn lower_ping_steering_stop() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        crate::lower_ping_steering_watch::cancel_watchers();
        match radial_steering::helper_support::request(HELPER_PIPE, r#"{"cmd":"stop"}"#, 1500) {
            Ok(line) => Ok(serde_json::from_str::<Value>(&line)
                .unwrap_or_else(|_| json!({"ok": true, "stopped": true}))),
            Err(_) => Ok(json!({
                "ok": true,
                "stopped": true,
                "wasActive": false,
                "note": "helper was not running; no owned routes were left behind by this session"
            })),
        }
    })
    .await
    .map_err(|error| format!("steering stop task failed: {error}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_requires_every_opt_in_guard_and_anti_cheat_consent() {
        let mut features = FeaturesConfig::default();
        assert!(can_start_steering(false, &features, true, true, true).is_err());
        assert!(can_start_steering(true, &features, true, true, true).is_err());
        features.network_path_engine = true;
        assert!(can_start_steering(true, &features, true, true, true).is_err());
        features.lower_ping_remote = true;
        assert!(can_start_steering(true, &features, false, true, true).is_err());
        assert!(can_start_steering(true, &features, true, false, true).is_err());
        features.lower_ping_steering = true;
        assert!(can_start_steering(true, &features, true, true, false)
            .unwrap_err()
            .contains("needs Guard"));
        if cfg!(windows) {
            assert!(can_start_steering(true, &features, true, true, true).is_ok());
        }
        assert!(!features.lower_ping_steering || cfg!(windows));
    }
}
