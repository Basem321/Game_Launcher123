#[path = "library_history.rs"]
mod library_history;
#[path = "library_launch.rs"]
mod library_launch;
#[path = "library_wheel.rs"]
mod library_wheel;
#[path = "library_wheel_helpers.rs"]
mod library_wheel_helpers;
#[path = "trusted_launch.rs"]
pub(crate) mod trusted_launch;
#[path = "trusted_records.rs"]
mod trusted_records;

#[cfg(test)]
#[path = "trusted_launch_tests.rs"]
mod trusted_launch_tests;

use crate::features::FeaturesConfig;
use library_launch::{
    get_imported_playtime_sync, get_local_game_art_sync, launch_game_sync, open_game_location_sync,
};
use library_wheel::{load_startup_wheel_sync, load_sub_wheel_sync};
use radial_core::models::DetectedGame;
use radial_media::time::{format_iso_utc_ms, Clock, SystemClock};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[tauri::command]
pub async fn discover_games() -> Result<Vec<DetectedGame>, String> {
    tauri::async_runtime::spawn_blocking(discover_games_sync)
        .await
        .map_err(|err| err.to_string())
}

/// Cached library (`library.json`) for instant first paint at
/// startup; the live `discover_games` scan replaces it in the
/// background. Applies the same hidden/Spacewar filtering as the
/// scan tail (the cache was written post-filter, so this is a
/// belt-and-braces pass for hand-edited caches).
#[tauri::command]
pub async fn get_cached_games() -> Result<Vec<DetectedGame>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let hidden = read_id_list(&data_dir().join("hidden.json"));
        Ok(
            radial_discovery::scan_service::load_library_cache(&data_dir().join("library.json"))
                .into_iter()
                .filter(|game| game_visible(game, &hidden))
                .collect::<Vec<DetectedGame>>(),
        )
    })
    .await
    .map_err(|err| err.to_string())?
}

/// Library visibility after discovery: only explicit user hides
/// (`hidden.json`) and the Spacewar/480 system entry are excluded.
/// A missing external metadata match NEVER removes a locally
/// discovered game — the legacy GameIdentityGate/NotAGame cache
/// verdicts are migrated away in `discover_games_sync` and are not
/// consulted here (or anywhere) anymore.
pub(crate) fn game_visible(game: &DetectedGame, hidden: &[String]) -> bool {
    let is_spacewar = game.steam_app_id.trim() == "480"
        || radial_core::naming::NameNormalizer::normalize(&game.name) == "spacewar";
    !is_spacewar && !contains_id(hidden, &game.unique_id)
}

/// One-time migration: strip legacy GameIdentityGate/NotAGame
/// records from `cache_failures.json`, preserving every unrelated
/// per-provider media failure entry. Returns entries removed.
fn migrate_legacy_identity_gate(path: &std::path::Path) -> usize {
    // Transactional: merges into the latest committed cache under
    // the shared path lock, so a concurrent resolver failure
    // record can never be lost (or resurrect gate entries).
    let removed = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = std::sync::Arc::clone(&removed);
    let _ = radial_media::failure_cache::MediaFailureCache::update_transaction(path, |cache| {
        counter.store(
            cache.remove_identity_gate_entries(),
            std::sync::atomic::Ordering::Relaxed,
        );
        Ok(())
    });
    removed.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn discover_games_sync() -> Vec<DetectedGame> {
    // Serialize scans process-wide: overlapping UI rescans queue
    // instead of accumulating provider worker threads.
    static SCAN_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    let _scan_guard = SCAN_LOCK
        .get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let hidden = read_id_list(&data_dir().join("hidden.json"));
    let migrated = migrate_legacy_identity_gate(&data_dir().join("cache_failures.json"));
    let previous_cached =
        radial_discovery::scan_service::load_library_cache(&data_dir().join("library.json"));
    let (games, mut diagnostics) = radial_discovery::scan_service::discover_with_timeouts(
        radial_discovery::providers::default_providers(),
        &previous_cached,
        std::time::Duration::from_secs(20),
        &std::sync::atomic::AtomicBool::new(false),
    );
    if migrated > 0 {
        diagnostics.push(format!(
            "migrated legacy identity-gate cache: removed {migrated} entries"
        ));
    }
    if !diagnostics.is_empty() {
        let log_dir = data_dir().join("Logs");
        if std::fs::create_dir_all(&log_dir).is_ok() {
            let log_path = log_dir.join("discovery.log");
            if std::fs::metadata(&log_path).is_ok_and(|metadata| metadata.len() > 1_048_576) {
                let backup = log_path.with_extension("log.1");
                let _ = std::fs::remove_file(&backup);
                let _ = std::fs::rename(&log_path, backup);
            }
            if let Ok(mut log) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log_path)
            {
                for diagnostic in diagnostics {
                    let _ = writeln!(
                        log,
                        "{} {}",
                        format_iso_utc_ms(SystemClock.now_unix_ms()),
                        diagnostic
                    );
                }
            }
        }
    }
    let visible: Vec<DetectedGame> = games
        .into_iter()
        .filter(|game| game_visible(game, &hidden))
        .collect();
    // Persist the merged library so the next startup's first paint
    // is fresh even if this session never rescans again.
    let _ = radial_discovery::scan_service::save_library_cache_atomic(
        &data_dir().join("library.json"),
        &visible,
    );
    visible
}

#[tauri::command]
pub async fn load_startup_wheel() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(load_startup_wheel_sync)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn load_sub_wheel(name: String, source: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || load_sub_wheel_sync(name, source))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn launch_game(
    launch_target: String,
    launch_args: String,
    exe_path: String,
    working_dir: String,
    name: String,
    unique_id: String,
    steam_app_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        launch_game_sync(
            launch_target,
            launch_args,
            exe_path,
            working_dir,
            name,
            unique_id,
            steam_app_id,
        )
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn get_pinned_ids() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(|| read_id_list(&data_dir().join("pins.json")))
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn toggle_pin(unique_id: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || toggle_pin_sync(unique_id))
        .await
        .map_err(|err| err.to_string())?
}

pub(super) fn toggle_pin_sync(unique_id: String) -> Result<bool, String> {
    if unique_id.trim().is_empty() {
        return Err("game ID is empty".to_owned());
    }
    let path = data_dir().join("pins.json");
    let mut ids = read_id_list(&path);
    let pinned = if let Some(index) = ids
        .iter()
        .position(|id| id.eq_ignore_ascii_case(&unique_id))
    {
        ids.remove(index);
        false
    } else {
        ids.push(unique_id);
        true
    };
    write_json_file(&path, &ids)?;
    Ok(pinned)
}

#[tauri::command]
pub async fn hide_game(unique_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || hide_game_sync(unique_id))
        .await
        .map_err(|err| err.to_string())?
}

pub(super) fn hide_game_sync(unique_id: String) -> Result<(), String> {
    if unique_id.trim().is_empty() {
        return Err("game ID is empty".to_owned());
    }
    let path = data_dir().join("hidden.json");
    let mut ids = read_id_list(&path);
    if !contains_id(&ids, &unique_id) {
        ids.push(unique_id);
        write_json_file(&path, &ids)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn open_game_location(
    launch_target: String,
    exe_path: String,
    unique_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        open_game_location_sync(launch_target, exe_path, unique_id)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn get_play_history() -> Result<HashMap<String, serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        read_json_file(&data_dir().join("launch_history.json")).unwrap_or_default()
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn get_imported_playtime() -> Result<HashMap<String, f64>, String> {
    tauri::async_runtime::spawn_blocking(get_imported_playtime_sync)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn get_local_game_art(label: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || get_local_game_art_sync(label))
        .await
        .map_err(|err| err.to_string())
}

pub(super) fn data_dir() -> PathBuf {
    FeaturesConfig::resolve_data_dir()
}

pub(super) fn read_id_list(path: &Path) -> Vec<String> {
    read_json_file(path).unwrap_or_default()
}

pub(super) fn contains_id(ids: &[String], id: &str) -> bool {
    ids.iter().any(|value| value.eq_ignore_ascii_case(id))
}

pub(super) fn read_json_file<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

pub(super) fn write_json_file<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    // BUG-090: all JSON writers share the locked atomic store.
    crate::json_store::store_json_value(path, value)
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
