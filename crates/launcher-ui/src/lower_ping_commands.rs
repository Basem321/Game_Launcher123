//! Transaction-safe Lower the Ping! toggle command.
//!
//! `settings.json` and `features.json` are separate atomic stores, so an
//! ON request persists only `LowerPingEnabled = true` then only
//! `network_path_engine = true`, preserving every unrelated field and
//! unknown key. If the second write fails, the first field is explicitly
//! rolled back to its previously loaded value and verified by reading it
//! back before reporting failure. OFF only persists
//! `LowerPingEnabled = false`, verifies it, then stops the loopback
//! simulation through the ungated sync stop helper; feature flags, Guard
//! settings, and owned routes are never changed or auto-restored.
//!
//! All cooperating writers/readers of `settings.json` and
//! `features.json` (in this process or in separate OS processes) share
//! `settings_tx::lock_settings_transaction()` (Windows named mutex keyed
//! by the canonical data directory, then in-process mutex), held across
//! this whole two-store operation. Cross-file persistence is best-effort
//! compensation, not a single disk-atomic transaction: a process that
//! dies between the two files leaves a detectable degraded state that
//! the UI shows and that OFF then ON recovers.

use crate::features::FeaturesConfig;
use crate::launcher_settings::{data_dir, LauncherSettings};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

trait LowerPingStore {
    fn load_settings(&mut self) -> LauncherSettings;
    fn save_settings_lower_ping(&mut self, enabled: bool) -> Result<(), String>;
    fn load_features(&mut self) -> FeaturesConfig;
    fn save_features_network_path(&mut self, enabled: bool) -> Result<(), String>;
    fn stop_simulation(&mut self) -> Result<(), String>;
}

struct FileStore {
    data_dir: PathBuf,
    features_path: PathBuf,
}

impl FileStore {
    fn new() -> Self {
        let dir = data_dir();
        let features_path = dir.join("features.json");
        Self {
            data_dir: dir,
            features_path,
        }
    }
}

/// Store errors returned to the UI must not disclose paths or secrets.
fn safe_store_error(error: String) -> String {
    if error.contains("corrupt") {
        "the data file is corrupt; original preserved and not overwritten".to_owned()
    } else if error.contains("lock") {
        "the data store is busy or locked".to_owned()
    } else {
        "the data could not be written".to_owned()
    }
}

impl LowerPingStore for FileStore {
    fn load_settings(&mut self) -> LauncherSettings {
        LauncherSettings::load(&self.data_dir)
    }

    fn save_settings_lower_ping(&mut self, enabled: bool) -> Result<(), String> {
        LauncherSettings::save_lower_ping_enabled(&self.data_dir, enabled)
            .map(|_| ())
            .map_err(safe_store_error)
    }

    fn load_features(&mut self) -> FeaturesConfig {
        FeaturesConfig::load_from(&self.features_path)
    }

    fn save_features_network_path(&mut self, enabled: bool) -> Result<(), String> {
        // Test-only fault injection for cross-process rollback tests; the
        // production lock and persistence code remain the real code.
        #[cfg(test)]
        if std::env::var_os("RADIAL_TX_TEST_FAIL_FEATURES_WRITE").is_some() {
            return Err("the data could not be written".to_owned());
        }
        FeaturesConfig::save_network_path_engine(&self.features_path, enabled)
            .map(|_| ())
            .map_err(safe_store_error)
    }

    fn stop_simulation(&mut self) -> Result<(), String> {
        // Recovery stays ungated: same in-process stop as
        // `network_path_simulator_stop`, never feature-flag gated.
        let _ = crate::network_path_commands::simulation::stop_reference_simulation_sync();
        Ok(())
    }
}

/// Authoritative state returned only after every required write (and OFF
/// stop) succeeded and the stores were read back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LowerPingState {
    pub lower_ping_enabled: bool,
    pub network_path_engine: bool,
    pub settings: LauncherSettings,
    pub features: FeaturesConfig,
}

fn rollback_settings<S: LowerPingStore>(
    store: &mut S,
    previous: &LauncherSettings,
    cause: String,
) -> String {
    match store.save_settings_lower_ping(previous.lower_ping_enabled) {
        Ok(()) => {
            let loaded = store.load_settings();
            if loaded.lower_ping_enabled == previous.lower_ping_enabled {
                format!(
                    "{cause}. Rolled back LowerPingEnabled to its previous saved value ({}); unrelated settings were left untouched.",
                    if previous.lower_ping_enabled { "On" } else { "Off" }
                )
            } else {
                format!(
                    "{cause}. Rollback of LowerPingEnabled could not be verified (authoritative LowerPingEnabled is {}; expected {}). Saved state may be inconsistent; reload required.",
                    loaded.lower_ping_enabled, previous.lower_ping_enabled
                )
            }
        }
        Err(rollback_error) => format!(
            "{cause}. Rollback of LowerPingEnabled also failed: {rollback_error}. Saved state may be inconsistent; reload required."
        ),
    }
}

fn enable_lower_ping<S: LowerPingStore>(
    store: &mut S,
    previous_settings: &LauncherSettings,
) -> Result<(), String> {
    if let Err(error) = store.save_settings_lower_ping(true) {
        // An ambiguous failure may still have replaced the field (for
        // example verification failed after the atomic replace). Restore
        // only LowerPingEnabled when the authoritative value changed.
        let current = store.load_settings();
        if current.lower_ping_enabled != previous_settings.lower_ping_enabled {
            return Err(rollback_settings(
                store,
                previous_settings,
                format!(
                    "Could not save LowerPingEnabled: {error}. Feature changes were not written."
                ),
            ));
        }
        return Err(format!(
            "Could not save LowerPingEnabled: {error}. No feature changes were written."
        ));
    }
    let persisted_settings = store.load_settings();
    if !persisted_settings.lower_ping_enabled {
        return Err(rollback_settings(
            store,
            previous_settings,
            "Could not verify LowerPingEnabled=true after saving".to_owned(),
        ));
    }

    let feature_result = store.save_features_network_path(true).and_then(|()| {
        if store.load_features().network_path_engine {
            Ok(())
        } else {
            Err("saved network_path_engine=true could not be verified".to_owned())
        }
    });
    if let Err(feature_error) = feature_result {
        return Err(rollback_settings(
            store,
            previous_settings,
            format!("Could not save network_path_engine: {feature_error}"),
        ));
    }
    Ok(())
}

fn update_lower_ping_in<S: LowerPingStore>(
    store: &mut S,
    enabled: bool,
) -> Result<LowerPingState, String> {
    let previous_settings = store.load_settings();
    if enabled {
        enable_lower_ping(store, &previous_settings)?;
    } else {
        store.save_settings_lower_ping(false).map_err(|error| {
            format!("Could not save LowerPingEnabled: {error}. No feature changes were written.")
        })?;
    }

    let settings = store.load_settings();
    let features = store.load_features();
    if settings.lower_ping_enabled != enabled {
        return Err(format!(
            "LowerPingEnabled could not be verified after saving (authoritative value is {}; expected {enabled}). Saved state may be inconsistent; reload required.",
            settings.lower_ping_enabled
        ));
    }
    if enabled && !features.network_path_engine {
        return Err("network_path_engine could not be verified after saving. Saved state may be inconsistent; reload required.".to_owned());
    }
    if !enabled {
        if let Err(error) = store.stop_simulation() {
            return Err(format!(
                "LowerPingEnabled was saved Off, but stopping the loopback simulation failed: {error}. Use Advanced -> Network Path -> Stop simulation. Saved settings were not rolled back."
            ));
        }
    }
    Ok(LowerPingState {
        lower_ping_enabled: settings.lower_ping_enabled,
        network_path_engine: features.network_path_engine,
        settings,
        features,
    })
}

/// Synchronous production transaction body used by the Tauri command and
/// by the cross-process test harness: acquires the cross-process +
/// in-process lock, then runs the two-store transaction on the real file
/// store. The guard is released on every return path.
pub(crate) fn set_lower_ping_enabled_sync(enabled: bool) -> Result<LowerPingState, String> {
    let _guard = crate::settings_tx::lock_settings_transaction()?;
    let mut store = FileStore::new();
    update_lower_ping_in(&mut store, enabled)
}

#[tauri::command]
pub async fn set_lower_ping_enabled(enabled: bool) -> Result<LowerPingState, String> {
    tauri::async_runtime::spawn_blocking(move || set_lower_ping_enabled_sync(enabled))
        .await
        .map_err(|error| format!("lower ping task failed: {error}"))?
}

#[cfg(test)]
#[path = "lower_ping_commands_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "lower_ping_commands_file_tests.rs"]
mod file_tests;

#[cfg(test)]
#[path = "lower_ping_concurrency_tests.rs"]
mod concurrency_tests;

#[cfg(test)]
#[path = "lower_ping_file_concurrency_tests.rs"]
mod file_concurrency_tests;

#[cfg(test)]
#[path = "lower_ping_cross_process_tests.rs"]
mod cross_process_tests;
