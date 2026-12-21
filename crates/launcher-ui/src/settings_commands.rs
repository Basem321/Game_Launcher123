use crate::features::FeaturesConfig;
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::legacy_theme::LegacyUiTheme;
use crate::p8_features;
use radial_core::models::DetectedGame;
use std::path::PathBuf;

/// Production read under the shared cross-process + in-process lock.
pub(crate) fn get_features_sync() -> Result<FeaturesConfig, String> {
    let _guard = crate::settings_tx::lock_settings_transaction()?;
    Ok(FeaturesConfig::load_from(&FeaturesConfig::default_path()))
}

/// Production changed-field write under the shared lock; locked core
/// flags (owner direction 2026-12-14) are forced back to `true` by
/// `save_fields_to` / `save_all_to`, so no settings payload can disable
/// them. The guarded Guard mutations remain backend-enforced
/// (`ensure_guard_controls`, agent pipe allowlist, exe-basename
/// validation, fail-closed).
pub(crate) fn set_features_sync(
    features: FeaturesConfig,
    changed: Option<Vec<String>>,
) -> Result<FeaturesConfig, String> {
    let _guard = crate::settings_tx::lock_settings_transaction()?;
    let path = FeaturesConfig::default_path();
    match changed {
        Some(fields) => features.save_fields_to(&path, &fields),
        None => features.save_all_to(&path),
    }
}

#[tauri::command]
pub async fn get_features() -> Result<FeaturesConfig, String> {
    tauri::async_runtime::spawn_blocking(get_features_sync)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn set_features(
    features: FeaturesConfig,
    changed: Option<Vec<String>>,
) -> Result<FeaturesConfig, String> {
    tauri::async_runtime::spawn_blocking(move || set_features_sync(features, changed))
        .await
        .map_err(|err| err.to_string())?
}

/// Production read under the shared cross-process + in-process lock.
pub(crate) fn get_launcher_settings_sync() -> Result<LauncherSettings, String> {
    let _guard = crate::settings_tx::lock_settings_transaction()?;
    Ok(LauncherSettings::load(&data_dir()))
}

/// Production changed-field write under the shared lock.
pub(crate) fn set_launcher_settings_sync(
    settings: LauncherSettings,
    changed: Option<Vec<String>>,
) -> Result<LauncherSettings, String> {
    let _guard = crate::settings_tx::lock_settings_transaction()?;
    let dir = data_dir();
    let online_changed = changed
        .as_ref()
        .is_none_or(|fields| fields.iter().any(|f| f == "onlineMediaEnabled"));
    let saved = match changed {
        Some(fields) => settings.save_fields(&dir, &fields)?,
        None => settings.save_all(&dir)?,
    };
    if online_changed {
        // Turning the online media service off/on changes which artwork
        // sources are available: clear negative artwork records atomically
        // so games retry immediately instead of waiting out the 24h TTL.
        let _config_guard = crate::artwork_commands::lock_artwork_config();
        crate::artwork_commands::clear_artwork_fail_records_locked(&dir.join("artwork"));
    }
    Ok(saved)
}

#[tauri::command]
pub async fn get_launcher_settings() -> Result<LauncherSettings, String> {
    tauri::async_runtime::spawn_blocking(get_launcher_settings_sync)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn set_launcher_settings(
    settings: LauncherSettings,
    changed: Option<Vec<String>>,
) -> Result<LauncherSettings, String> {
    let saved =
        tauri::async_runtime::spawn_blocking(move || set_launcher_settings_sync(settings, changed))
            .await
            .map_err(|err| err.to_string())??;
    // Push the new mix into the audio worker so mute/volume changes silence
    // or re-level already-running loops immediately (no restart needed).
    // Runs after the persistence guard is released.
    crate::audio::apply_settings_mix();
    Ok(saved)
}

#[tauri::command]
pub async fn get_ui_theme() -> Result<LegacyUiTheme, String> {
    tauri::async_runtime::spawn_blocking(LegacyUiTheme::load)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn get_accent_for_game(candidate_hex: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        let settings = LauncherSettings::load(&data_dir());
        p8_features::contrast_safe_accent(
            &candidate_hex,
            settings.accent_colors || features.accent_per_game,
        )
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn search_games(query: String) -> Result<Vec<DetectedGame>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        let games = crate::library_commands::discover_games_sync();
        p8_features::filter_games_by_query(&games, &query, features.hotkey_search)
            .into_iter()
            .cloned()
            .collect()
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn get_theme_override() -> Result<Option<p8_features::ThemeOverride>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        p8_features::load_theme_override(&data_dir().join("themes.json"), features.themes_json)
    })
    .await
    .map_err(|err| err.to_string())
}

/// BUG-088: export/import paths typed into a prompt must stay inside
/// justified user locations (app data dir, Documents, Desktop) and
/// never traverse elsewhere or overwrite non-JSON targets silently.
fn justified_export_path(raw: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(raw.trim());
    if path
        .extension()
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("json"))
    {
        return Err("export/import path must be a .json file".to_owned());
    }
    let mut roots: Vec<PathBuf> = vec![data_dir()];
    if let Some(documents) = dirs::document_dir() {
        roots.push(documents);
    }
    if let Some(desktop) = dirs::desktop_dir() {
        roots.push(desktop);
    }
    let canonical_parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.canonicalize())
        .transpose()
        .map_err(|e| e.to_string())?;
    let Some(parent) = canonical_parent else {
        return Err("export/import path has no parent directory".to_owned());
    };
    if let Ok(data_root) = data_dir().canonicalize() {
        let reserved = [
            "settings.json",
            "features.json",
            "library.json",
            "guard.json",
            "keys.json",
            "network_path.json",
            "network_path_secrets.json",
            "network_path_routes.json",
        ];
        let targets_store = parent == data_root
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| reserved.iter().any(|r| name.eq_ignore_ascii_case(r)));
        if targets_store {
            return Err("export/import path cannot target a launcher data file".to_owned());
        }
    }
    let allowed = roots.iter().any(|root| {
        root.canonicalize()
            .map(|root| parent.starts_with(&root))
            .unwrap_or(false)
    });
    if !allowed {
        return Err(
            "export/import path must be inside your RadialLauncher data folder, Documents, or Desktop"
                .to_owned(),
        );
    }
    Ok(path)
}

#[tauri::command]
pub async fn export_settings(dest_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        let dest = justified_export_path(&dest_path)?;
        p8_features::export_settings_file(
            dest.as_path(),
            &features,
            features.settings_export_import,
        )
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn import_settings(src_path: String) -> Result<FeaturesConfig, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        let src = justified_export_path(&src_path)?;
        p8_features::import_settings_file(src.as_path(), features.settings_export_import)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn poll_gamepad() -> Result<Option<u16>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        p8_features::poll_xinput_buttons(features.xinput)
    })
    .await
    .map_err(|err| err.to_string())
}
#[cfg(test)]
mod tests {
    use crate::features::FeaturesConfig;
    use std::path::PathBuf;

    /// Locked core flags (owner direction 2026-12-14): `guard_controls`
    /// can no longer be turned off through the settings store — saving
    /// `false` still loads `true`. Opt-in flags (e.g. cinematic_mode)
    /// round-trip both ways.
    #[test]
    fn locked_core_flags_stay_true_through_settings_store() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/settings-guard-flag");
        let path = dir.join("features.json");
        for value in [true, false] {
            let cfg = FeaturesConfig {
                guard_controls: value,
                cinematic_mode: value,
                ..Default::default()
            };
            cfg.save_to(&path).unwrap();
            let loaded = FeaturesConfig::load_from(&path);
            assert!(loaded.guard_controls, "locked core flag stays on");
            assert_eq!(loaded.cinematic_mode, value, "opt-in flag round-trips");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
