use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Feature flags persisted in `%APPDATA%\RadialLauncher\features.json`.
/// Every boolean flag defaults to `false` (D5 / P8).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeaturesConfig {
    pub use_tauri_launcher: bool,
    // Batch 1
    pub accent_per_game: bool,
    pub playtime_lastplayed: bool,
    pub pin_collections: bool,
    pub images_per_slice: bool,
    // Batch 2
    pub hotkey_search: bool,
    pub tray_single_instance: bool,
    pub welcome_first_run: bool,
    pub xinput: bool,
    pub themes_json: bool,
    pub cinematic_mode: bool,
    pub settings_export_import: bool,
    pub guard_controls: bool,
    pub global_hotkey: Option<String>,
    // Mascot extras
    pub mascot_poke: bool,
    pub mascot_jetpack: bool,
    pub mascot_steam_vapor: bool,
}

impl FeaturesConfig {
    pub fn resolve_data_dir() -> PathBuf {
        std::env::var_os("RADIAL_LAUNCHER_DATA_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("RadialLauncher")
            })
    }

    pub fn default_path() -> PathBuf {
        Self::resolve_data_dir().join("features.json")
    }

    pub fn load_from(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_features_default_to_false_and_round_trip() {
        let cfg = FeaturesConfig::default();
        assert!(!cfg.use_tauri_launcher);
        assert!(!cfg.accent_per_game);
        assert!(!cfg.playtime_lastplayed);
        assert!(!cfg.pin_collections);
        assert!(!cfg.images_per_slice);
        assert!(!cfg.hotkey_search);
        assert!(!cfg.tray_single_instance);
        assert!(!cfg.welcome_first_run);
        assert!(!cfg.xinput);
        assert!(!cfg.themes_json);
        assert!(!cfg.cinematic_mode);
        assert!(!cfg.settings_export_import);
        assert!(!cfg.guard_controls);
        assert!(cfg.global_hotkey.is_none());
        assert!(!cfg.mascot_poke);
        assert!(!cfg.mascot_jetpack);
        assert!(!cfg.mascot_steam_vapor);

        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/features");
        let path = dir.join("features.json");
        let custom = FeaturesConfig {
            accent_per_game: true,
            ..Default::default()
        };
        custom.save_to(&path).unwrap();
        let loaded = FeaturesConfig::load_from(&path);
        assert!(loaded.accent_per_game);
        assert!(!loaded.use_tauri_launcher);
        let _ = fs::remove_dir_all(&dir);
    }
}
