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

#[tauri::command]
pub async fn export_settings(dest_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let features = FeaturesConfig::load_from(&FeaturesConfig::default_path());
        p8_features::export_settings_file(
            PathBuf::from(dest_path).as_path(),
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
        p8_features::import_settings_file(
            PathBuf::from(src_path).as_path(),
            features.settings_export_import,
        )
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
