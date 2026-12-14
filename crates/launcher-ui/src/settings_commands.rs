use crate::features::FeaturesConfig;
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::legacy_theme::LegacyUiTheme;
use crate::p8_features;
use radial_core::models::DetectedGame;
use std::path::PathBuf;

#[tauri::command]
pub async fn get_features() -> Result<FeaturesConfig, String> {
    tauri::async_runtime::spawn_blocking(|| {
        FeaturesConfig::load_from(&FeaturesConfig::default_path())
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn set_features(features: FeaturesConfig) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Owner approval 2026-12-14 reverses the BUG-091 posture for
        // `guard_controls`: the Settings checkbox is the user's own
        // explicit toggle, so the flag round-trips like every other
        // feature. The mutations it gates remain backend-enforced
        // (`ensure_guard_controls`, agent pipe allowlist, exe-basename
        // validation, service fail-closed checks) — see guard_commands.
        features
            .save_to(&FeaturesConfig::default_path())
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn get_launcher_settings() -> Result<LauncherSettings, String> {
    tauri::async_runtime::spawn_blocking(|| LauncherSettings::load(&data_dir()))
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn set_launcher_settings(settings: LauncherSettings) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || settings.save(&data_dir()))
        .await
        .map_err(|err| err.to_string())??;
    // Push the new mix into the audio worker so mute/volume changes silence
    // or re-level already-running loops immediately (no restart needed).
    crate::audio::apply_settings_mix();
    Ok(())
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

    /// Owner approval 2026-12-14: `guard_controls` is settable from
    /// Settings like every other flag (reverses BUG-091). The flag
    /// round-trips both ways through the on-disk store; the gated
    /// commands enforce it backend-side (see guard_commands tests).
    #[test]
    fn guard_controls_round_trips_both_ways_through_settings_store() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/settings-guard-flag");
        let path = dir.join("features.json");
        for value in [true, false] {
            let cfg = FeaturesConfig {
                guard_controls: value,
                ..Default::default()
            };
            cfg.save_to(&path).unwrap();
            assert_eq!(FeaturesConfig::load_from(&path).guard_controls, value);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
