//! Core data models matching C# `library.json`, `ItemConfig`, and `settings.json` schemas.

use crate::naming::{NameCleaner, NameNormalizer};
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use std::path::Path;
use serde_json::{Map, Value};

/// Matches C# `RadialLauncher.Core.Models.DetectedGame` (`library.json` schema).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DetectedGame {
    pub name: String,
    pub source: String,
    #[serde(default)]
    pub launch_target: String,
    #[serde(default)]
    pub launch_args: String,
    #[serde(default)]
    pub install_dir: String,
    #[serde(default)]
    pub exe_path: String,
    #[serde(default)]
    pub steam_app_id: String,
    #[serde(default)]
    pub unique_id: String,
    #[serde(default)]
    pub raw_name: Option<String>,
}

impl DetectedGame {
    /// Mirrors C# `DetectedGame.GetMediaLookupName` for local folder discoveries.
    pub fn get_media_lookup_name(&self) -> &str {
        if let Some(raw) = self.raw_name.as_deref().filter(|value| !value.trim().is_empty()) {
            return raw;
        }
        if self.source.eq_ignore_ascii_case("FolderScan") {
            let folder = Path::new(self.install_dir.trim_end_matches(['\\', '/']))
                .file_name()
                .and_then(|value| value.to_str());
            if let Some(folder) = folder.filter(|value| display_matches(value, &self.name)) {
                return folder;
            }
            if self.launch_target.to_ascii_lowercase().ends_with(".lnk") {
                if let Some(stem) = Path::new(&self.launch_target).file_stem().and_then(|v| v.to_str()) {
                    if display_matches(stem, &self.name) {
                        return stem;
                    }
                }
            }
        }
        &self.name
    }
}

fn display_matches(candidate: &str, display_name: &str) -> bool {
    !candidate.trim().is_empty()
        && NameNormalizer::are_same_game(&NameCleaner::clean(candidate), display_name)
}

/// Matches C# `ItemConfig` for wheel layout and sorting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase")]
pub struct ItemConfig {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub icon_path: Option<String>,
    #[serde(default)]
    pub args: Option<String>,
    #[serde(default)]
    pub working_dir: Option<String>,
    #[serde(default)]
    pub wheel: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub desc: Option<String>,
    #[serde(default)]
    pub universe: Option<String>,
    #[serde(default)]
    pub franchise: Option<Vec<ItemConfig>>,
    #[serde(default)]
    pub steam_app_id: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub unique_id: Option<String>,
    #[serde(default)]
    pub exe_path: Option<String>,
    #[serde(default)]
    pub media_lookup_name: Option<String>,
    #[serde(default)]
    pub genre: Option<String>,
}

/// Matches the public fields in C# `GroupConfig` used by wheel JSON files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GroupConfig {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub icon_path: Option<String>,
    #[serde(default = "default_accent")]
    pub accent: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub center: Option<String>,
    #[serde(default)]
    pub items: Vec<ItemConfig>,
}

fn default_accent() -> Option<String> {
    Some("#FF7A2E".into())
}

impl Default for GroupConfig {
    fn default() -> Self {
        Self {
            name: None,
            icon_path: None,
            accent: default_accent(),
            theme: None,
            source: None,
            center: None,
            items: Vec::new(),
        }
    }
}

/// Non-secret `%APPDATA%\RadialLauncher\settings.json` fields, matching `AppSettings`.
/// Encrypted credentials are opaque blobs here; Rust never decrypts or logs them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LauncherSettings {
    #[serde(default)]
    pub igdb_credentials_configured: bool,
    #[serde(default)]
    pub steam_grid_db_key_configured: bool,
    #[serde(default)]
    pub igdb_client_id: String,
    #[serde(default)]
    pub media_proxy_url: String,
    #[serde(default)]
    pub igdb_client_secret_encrypted: String,
    #[serde(default)]
    pub steam_grid_db_api_key_encrypted: String,
    #[serde(default)]
    pub has_igdb_credentials: bool,
    #[serde(default)]
    pub has_steam_grid_db_key: bool,
    #[serde(default)]
    pub sounds_enabled: bool,
    #[serde(default = "default_volume")]
    pub sound_volume: f64,
    #[serde(default = "default_true")]
    pub accent_colors: bool,
    #[serde(default = "default_true")]
    pub slide_artwork: bool,
    #[serde(default = "default_true")]
    pub spin_enabled: bool,
    #[serde(default = "default_true")]
    pub mascot_animation_enabled: bool,
    #[serde(default)]
    pub mascot_easter_egg_voice: bool,
    #[serde(default)]
    pub game_guard_enabled: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Serialize for LauncherSettings {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_map(Some(17 + self.extra.len()))?;
        state.serialize_entry("IgdbCredentialsConfigured", &self.igdb_credentials_configured)?;
        state.serialize_entry("SteamGridDbKeyConfigured", &self.steam_grid_db_key_configured)?;
        state.serialize_entry("IgdbClientId", &self.igdb_client_id)?;
        state.serialize_entry("MediaProxyUrl", &self.media_proxy_url)?;
        state.serialize_entry("SoundsEnabled", &self.sounds_enabled)?;
        state.serialize_entry("SoundVolume", &self.sound_volume)?;
        state.serialize_entry("AccentColors", &self.accent_colors)?;
        state.serialize_entry("SlideArtwork", &self.slide_artwork)?;
        state.serialize_entry("SpinEnabled", &self.spin_enabled)?;
        state.serialize_entry("MascotAnimationEnabled", &self.mascot_animation_enabled)?;
        state.serialize_entry("MascotEasterEggVoice", &self.mascot_easter_egg_voice)?;
        state.serialize_entry("GameGuardEnabled", &self.game_guard_enabled)?;
        state.serialize_entry("IgdbClientSecretEncrypted", &self.igdb_client_secret_encrypted)?;
        state.serialize_entry("SteamGridDbApiKeyEncrypted", &self.steam_grid_db_api_key_encrypted)?;
        state.serialize_entry("HasMediaProxy", &self.has_media_proxy())?;
        state.serialize_entry("HasIgdbCredentials", &self.has_igdb_credentials)?;
        state.serialize_entry("HasSteamGridDbKey", &self.has_steam_grid_db_key)?;
        for (key, value) in &self.extra {
            if key != "HasMediaProxy" {
                state.serialize_entry(key, value)?;
            }
        }
        state.end()
    }
}

impl LauncherSettings {
    fn has_media_proxy(&self) -> bool {
        let value = self.media_proxy_url.trim();
        if value.is_empty() {
            return false;
        }
        let normalized = if value.ends_with('/') {
            value.to_owned()
        } else {
            format!("{value}/")
        };
        let Some((scheme, rest)) = normalized.split_once(':') else {
            return false;
        };
        let mut scheme_chars = scheme.chars();
        let valid_scheme = scheme_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https");
        valid_scheme
            && rest.starts_with("//")
            && rest[2..].split(['/', '?', '#']).next().is_some_and(|host| {
                !host.is_empty() && !host.chars().any(char::is_whitespace)
            })
    }
}

fn default_volume() -> f64 {
    0.7
}
fn default_true() -> bool {
    true
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            igdb_credentials_configured: false,
            steam_grid_db_key_configured: false,
            igdb_client_id: String::new(),
            media_proxy_url: String::new(),
            igdb_client_secret_encrypted: String::new(),
            steam_grid_db_api_key_encrypted: String::new(),
            has_igdb_credentials: false,
            has_steam_grid_db_key: false,
            sounds_enabled: true,
            sound_volume: 0.7,
            accent_colors: true,
            slide_artwork: true,
            spin_enabled: true,
            mascot_animation_enabled: true,
            mascot_easter_egg_voice: false,
            game_guard_enabled: false,
            extra: Map::new(),
        }
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::{DetectedGame, GroupConfig, ItemConfig, LauncherSettings};
    use serde::Deserialize;
    use serde_json::Value;

    #[derive(Deserialize)] struct Fixture { game: Value, group: Value, item: Value, settings: Value, #[serde(rename="settingsSchema")] settings_schema: Vec<String> }

    #[test]
    fn model_and_settings_fixtures_match_csharp_json_contracts() {
        let fixture: Fixture = serde_json::from_str(include_str!("../../../tests/fixtures/models.json")).unwrap();
        let game: DetectedGame = serde_json::from_value(fixture.game).unwrap();
        assert_eq!(game.get_media_lookup_name(), "Example Game");
        let item: ItemConfig = serde_json::from_value(fixture.item).unwrap();
        assert_eq!(item.label.as_deref(), Some("Example Game"));
        let group: GroupConfig = serde_json::from_value(fixture.group).unwrap();
        assert_eq!(group.accent.as_deref(), Some("#FF7A2E"));
        let settings: LauncherSettings = serde_json::from_value(fixture.settings).unwrap();
        assert!(!settings.game_guard_enabled);
        assert_eq!(settings.sound_volume, 0.7);
        let written = serde_json::to_value(settings).unwrap();
        let mut actual: Vec<String> = written.as_object().unwrap().keys().cloned().collect();
        let mut expected = fixture.settings_schema;
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected);
    }

    #[test]
    fn launcher_settings_round_trip_unknown_fields_without_overwriting_them() {
        let raw = r#"{"SoundVolume":0.4,"FutureLauncherOption":{"enabled":true,"label":"keep"}}"#;
        let settings: LauncherSettings = serde_json::from_str(raw).unwrap();
        let written = serde_json::to_value(settings).unwrap();

        assert_eq!(written["FutureLauncherOption"]["enabled"], true);
        assert_eq!(written["FutureLauncherOption"]["label"], "keep");
    }

    #[test]
    fn media_proxy_matches_csharp_http_scheme_validation() {
        let mut settings = LauncherSettings::default();
        for value in ["ftp://proxy.example", "file:///tmp/proxy", "http:/proxy", "http://"] {
            settings.media_proxy_url = value.into();
            assert!(!settings.has_media_proxy(), "accepted {value}");
        }
        for value in ["http://proxy.example", "https://proxy.example/path"] {
            settings.media_proxy_url = value.into();
            assert!(settings.has_media_proxy(), "rejected {value}");
        }
    }
}
