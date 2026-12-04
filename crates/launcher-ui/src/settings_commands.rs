use crate::features::FeaturesConfig;
use crate::launcher_settings::{data_dir, LauncherSettings};
use crate::legacy_theme::LegacyUiTheme;
use crate::p8_features;
use radial_core::models::DetectedGame;
use std::path::PathBuf;

#[tauri::command]
pub fn get_features() -> FeaturesConfig {
    FeaturesConfig::load_from(&FeaturesConfig::default_path())
}

#[tauri::command]
pub fn set_features(features: FeaturesConfig) -> Result<(), String> {
    features
        .save_to(&FeaturesConfig::default_path())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_launcher_settings() -> LauncherSettings {
    LauncherSettings::load(&data_dir())
}

#[tauri::command]
pub fn set_launcher_settings(settings: LauncherSettings) -> Result<(), String> {
    settings.save(&data_dir())
}

#[tauri::command]
pub fn get_ui_theme() -> LegacyUiTheme {
    LegacyUiTheme::load()
}

#[tauri::command]
pub fn get_accent_for_game(candidate_hex: String) -> String {
    let features = get_features();
    let settings = LauncherSettings::load(&data_dir());
    p8_features::contrast_safe_accent(
        &candidate_hex,
        settings.accent_colors || features.accent_per_game,
    )
}

#[tauri::command]
pub fn search_games(query: String) -> Vec<DetectedGame> {
    let features = get_features();
    let games = crate::library_commands::discover_games();
    p8_features::filter_games_by_query(&games, &query, features.hotkey_search)
        .into_iter()
        .cloned()
        .collect()
}

#[tauri::command]
pub fn get_theme_override() -> Option<p8_features::ThemeOverride> {
    let features = get_features();
    p8_features::load_theme_override(&data_dir().join("themes.json"), features.themes_json)
}

#[tauri::command]
pub fn export_settings(dest_path: String) -> Result<(), String> {
    let features = get_features();
    p8_features::export_settings_file(
        PathBuf::from(dest_path).as_path(),
        &features,
        features.settings_export_import,
    )
}

#[tauri::command]
pub fn import_settings(src_path: String) -> Result<FeaturesConfig, String> {
    let features = get_features();
    p8_features::import_settings_file(
        PathBuf::from(src_path).as_path(),
        features.settings_export_import,
    )
}

#[tauri::command]
pub fn poll_gamepad() -> Option<u16> {
    let features = get_features();
    p8_features::poll_xinput_buttons(features.xinput)
}
