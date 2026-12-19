//! Child-process worker for the cross-process transaction tests.
//!
//! The parent test spawns the same test binary with `--exact
//! ...::cross_process_child_worker` and environment variables selecting a
//! role. Each child uses the production locking and persistence code
//! (`lock_settings_transaction`, `set_lower_ping_enabled_sync`,
//! `set_launcher_settings_sync`, `set_features_sync`, `FileStore`,
//! `update_lower_ping_in`, `LauncherSettings`/`FeaturesConfig` field
//! writes) against the data directory passed in
//! `RADIAL_LAUNCHER_DATA_DIR`. Handshakes use stdout lines and stdin
//! commands (`GO`/`RELEASE`) with no sleeps.

use super::super::*;
use crate::settings_commands::{set_features_sync, set_launcher_settings_sync};
use crate::settings_tx::lock_settings_transaction;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

fn out_line(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn wait_command() -> Option<String> {
    let mut line = String::new();
    let mut stdin = std::io::stdin().lock();
    match stdin.read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim().to_owned()),
    }
}

fn lower_ping_json(pid: u32, result: &Result<LowerPingState, String>) -> Value {
    match result {
        Ok(state) => json!({
            "pid": pid,
            "ok": true,
            "lowerPingEnabled": state.lower_ping_enabled,
            "networkPathEngine": state.network_path_engine,
            "soundVolume": state.settings.sound_volume,
            "displayMode": state.settings.display_mode,
            "gameGuardEnabled": state.settings.game_guard_enabled,
            "cinematicMode": state.features.cinematic_mode,
            "themesJson": state.features.themes_json,
        }),
        Err(error) => json!({"pid": pid, "ok": false, "error": error}),
    }
}

fn run_lower_ping(enabled: bool) -> Result<(), String> {
    let pid = std::process::id();
    out_line(&format!("READY {pid}"));
    let Some(command) = wait_command() else {
        return Err("stdin closed before GO".to_owned());
    };
    if command != "GO" {
        return Err(format!("unexpected command {command}"));
    }
    let result = set_lower_ping_enabled_sync(enabled);
    out_line(&format!("RESULT {}", lower_ping_json(pid, &result)));
    Ok(())
}

fn run_lower_ping_abandoned() -> Result<(), String> {
    let pid = std::process::id();
    out_line(&format!("READY {pid}"));
    let Some(command) = wait_command() else {
        return Err("stdin closed before GO".to_owned());
    };
    if command != "GO" {
        return Err(format!("unexpected command {command}"));
    }
    let value = match lock_settings_transaction() {
        Ok(guard) => {
            let abandoned = guard.was_abandoned();
            let mut store = FileStore::new();
            let outcome = update_lower_ping_in(&mut store, true);
            drop(guard);
            let mut value = lower_ping_json(pid, &outcome);
            value["abandoned"] = Value::Bool(abandoned);
            value
        }
        Err(error) => json!({"pid": pid, "ok": false, "error": error}),
    };
    out_line(&format!("RESULT {value}"));
    Ok(())
}

fn run_settings_field() -> Result<(), String> {
    let pid = std::process::id();
    let field = std::env::var("RADIAL_TX_FIELD").map_err(|_| "missing field".to_owned())?;
    let raw = std::env::var("RADIAL_TX_VALUE").unwrap_or_default();
    // Snapshot BEFORE the handshake so the save is a stale-snapshot
    // changed-field update, like a UI save racing another process.
    let mut snapshot = LauncherSettings::load(&data_dir());
    match field.as_str() {
        "soundVolume" => {
            snapshot.sound_volume = raw.parse().map_err(|_| "bad soundVolume".to_owned())?
        }
        "displayMode" => snapshot.display_mode = raw.clone(),
        "gameGuardEnabled" => snapshot.game_guard_enabled = raw == "true",
        "mediaProxyUrl" => snapshot.media_proxy_url = raw.clone(),
        _ => return Err(format!("unsupported settings field {field}")),
    }
    out_line(&format!("READY {pid}"));
    let Some(command) = wait_command() else {
        return Err("stdin closed before GO".to_owned());
    };
    if command != "GO" {
        return Err(format!("unexpected command {command}"));
    }
    let value = match set_launcher_settings_sync(snapshot, Some(vec![field])) {
        Ok(saved) => json!({
            "pid": pid,
            "ok": true,
            "soundVolume": saved.sound_volume,
            "displayMode": saved.display_mode,
            "gameGuardEnabled": saved.game_guard_enabled,
        }),
        Err(error) => json!({"pid": pid, "ok": false, "error": error}),
    };
    out_line(&format!("RESULT {value}"));
    Ok(())
}

fn run_feature_field() -> Result<(), String> {
    let pid = std::process::id();
    let field = std::env::var("RADIAL_TX_FIELD").map_err(|_| "missing field".to_owned())?;
    let raw = std::env::var("RADIAL_TX_VALUE").unwrap_or_default();
    let enabled = raw == "true";
    let mut snapshot = FeaturesConfig::load_from(&FeaturesConfig::default_path());
    match field.as_str() {
        "cinematic_mode" => snapshot.cinematic_mode = enabled,
        "themes_json" => snapshot.themes_json = enabled,
        "images_per_slice" => snapshot.images_per_slice = enabled,
        "settings_export_import" => snapshot.settings_export_import = enabled,
        _ => return Err(format!("unsupported feature field {field}")),
    }
    out_line(&format!("READY {pid}"));
    let Some(command) = wait_command() else {
        return Err("stdin closed before GO".to_owned());
    };
    if command != "GO" {
        return Err(format!("unexpected command {command}"));
    }
    let value = match set_features_sync(snapshot, Some(vec![field])) {
        Ok(saved) => json!({
            "pid": pid,
            "ok": true,
            "cinematicMode": saved.cinematic_mode,
            "themesJson": saved.themes_json,
            "imagesPerSlice": saved.images_per_slice,
        }),
        Err(error) => json!({"pid": pid, "ok": false, "error": error}),
    };
    out_line(&format!("RESULT {value}"));
    Ok(())
}

fn run_hold(partial_on: bool) -> Result<(), String> {
    let pid = std::process::id();
    out_line(&format!("READY {pid}"));
    let Some(command) = wait_command() else {
        return Err("stdin closed before GO".to_owned());
    };
    if command != "GO" {
        return Err(format!("unexpected command {command}"));
    }
    let guard = match lock_settings_transaction() {
        Ok(guard) => guard,
        Err(error) => {
            out_line(&format!(
                "RESULT {}",
                json!({"pid": pid, "ok": false, "error": error})
            ));
            return Ok(());
        }
    };
    if partial_on {
        if let Err(error) = LauncherSettings::save_lower_ping_enabled(&data_dir(), true) {
            out_line(&format!(
                "RESULT {}",
                json!({"pid": pid, "ok": false, "error": error})
            ));
            return Ok(());
        }
        out_line(&format!("PARTIAL {pid}"));
    } else {
        out_line(&format!("LOCKED {pid}"));
    }
    loop {
        match wait_command().as_deref() {
            Some("RELEASE") => {
                out_line(&format!("RELEASED {pid}"));
                break;
            }
            Some("EXIT") | None => break,
            Some(_) => continue,
        }
    }
    drop(guard);
    Ok(())
}

fn read_raw(path: &std::path::Path) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

fn run_inspect() -> Result<(), String> {
    let pid = std::process::id();
    out_line(&format!("READY {pid}"));
    let Some(command) = wait_command() else {
        return Err("stdin closed before GO".to_owned());
    };
    if command != "GO" {
        return Err(format!("unexpected command {command}"));
    }
    let guard = match lock_settings_transaction() {
        Ok(guard) => guard,
        Err(error) => {
            out_line(&format!(
                "RESULT {}",
                json!({"pid": pid, "ok": false, "error": error})
            ));
            return Ok(());
        }
    };
    let abandoned = guard.was_abandoned();
    let dir = data_dir();
    let settings_raw = read_raw(&dir.join("settings.json"));
    let features_raw = read_raw(&dir.join("features.json"));
    let settings = LauncherSettings::load(&dir);
    let features = FeaturesConfig::load_from(&dir.join("features.json"));
    let value = json!({
        "pid": pid,
        "ok": true,
        "abandoned": abandoned,
        "lowerPingEnabled": settings.lower_ping_enabled,
        "networkPathEngine": features.network_path_engine,
        "degraded": settings.lower_ping_enabled && !features.network_path_engine,
        "soundVolume": settings.sound_volume,
        "gameGuardEnabled": settings.game_guard_enabled,
        "displayMode": settings.display_mode,
        "cinematicMode": features.cinematic_mode,
        "settingsRaw": settings_raw,
        "featuresRaw": features_raw,
    });
    drop(guard);
    out_line(&format!("RESULT {value}"));
    Ok(())
}

/// Harness entry point. Without `RADIAL_TX_CHILD_ROLE` (normal `cargo test`
/// run) it returns immediately; the parent spawns the test binary with
/// `--exact <this test>` and a role to run a real separate OS process.
#[test]
fn cross_process_child_worker() {
    let Ok(role) = std::env::var("RADIAL_TX_CHILD_ROLE") else {
        return;
    };
    if role.is_empty() {
        return;
    }
    let result = match role.as_str() {
        "lower_ping_on" => run_lower_ping(true),
        "lower_ping_off" => run_lower_ping(false),
        "lower_ping_on_abandoned" => run_lower_ping_abandoned(),
        "settings_field" => run_settings_field(),
        "feature_field" => run_feature_field(),
        "hold_lock" => run_hold(false),
        "partial_on_hold" => run_hold(true),
        "inspect" => run_inspect(),
        other => Err(format!("unknown child role {other}")),
    };
    if let Err(error) = result {
        eprintln!("CHILD_ERROR {error}");
        std::process::exit(3);
    }
}
