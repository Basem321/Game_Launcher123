use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

/// Feature flags persisted in `%APPDATA%\RadialLauncher\features.json`.
///
/// Phase 3 (Rust-only parity): `playtime_lastplayed`, `hotkey_search`, and
/// `tray_single_instance` default to `true` for fresh/missing keys because
/// they are local, user-session features with no security-sensitive effect
/// (process-presence polling of launcher-launched games only, an in-UI `/`
/// search plus one configurable global hotkey, and a single-instance mutex
/// with a tray icon). Explicit `false` values already saved by the user are
/// always respected.
///
/// `guard_controls` also defaults to `true` (owner approval 2026-12-14,
/// overriding the earlier default-off/BUG-091 posture): the owner asked to
/// start/stop the Guard from the app at any time. Interactive Guard
/// mutations (start, restore, protect, profile) stay backend-gated on this
/// flag; Stop (Off/rollback) is deliberately never gated. An explicit
/// `false` saved by an existing install is respected until the user ticks
/// "Interactive Guard controls" in Settings.
///
/// Owner-directed defaults (2026-12-14): core features default ON —
/// `use_tauri_launcher` (the tray must open this Tauri UI, not the retired
/// C# launcher), `accent_per_game`, `pin_collections`, `welcome_first_run`
/// (self-limiting, once per install), and `xinput` (gamepad navigation).
/// Four flags stay opt-in `false`: `images_per_slice` (artwork decode cost
/// on the animated wheel), `themes_json` (power-user theme overrides),
/// `cinematic_mode` (pure cosmetic preference), and
/// `settings_export_import` (file import/export surface, enable when
/// needed). Explicit saved values always win over these defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeaturesConfig {
    #[serde(default = "default_true")]
    pub use_tauri_launcher: bool,
    // Batch 1
    #[serde(default = "default_true")]
    pub accent_per_game: bool,
    #[serde(default = "default_true")]
    pub playtime_lastplayed: bool,
    #[serde(default = "default_true")]
    pub pin_collections: bool,
    pub images_per_slice: bool,
    // Batch 2
    #[serde(default = "default_true")]
    pub hotkey_search: bool,
    #[serde(default = "default_true")]
    pub tray_single_instance: bool,
    #[serde(default = "default_true")]
    pub welcome_first_run: bool,
    #[serde(default = "default_true")]
    pub xinput: bool,
    pub themes_json: bool,
    pub cinematic_mode: bool,
    pub settings_export_import: bool,
    #[serde(default = "default_true")]
    pub guard_controls: bool,
    pub global_hotkey: Option<String>,
}

impl Default for FeaturesConfig {
    fn default() -> Self {
        Self {
            use_tauri_launcher: true,
            accent_per_game: true,
            playtime_lastplayed: true,
            pin_collections: true,
            images_per_slice: false,
            hotkey_search: true,
            tray_single_instance: true,
            welcome_first_run: true,
            xinput: true,
            themes_json: false,
            cinematic_mode: false,
            settings_export_import: false,
            guard_controls: true,
            global_hotkey: None,
        }
    }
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
        // BUG-090: merge known fields into the existing object through
        // the shared atomic store so unknown/future keys survive and a
        // corrupt file is preserved rather than silently replaced.
        let known = serde_json::to_value(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let known = known
            .as_object()
            .ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "features must be an object",
                )
            })?
            .clone();
        crate::json_store::update_json_object(path, |obj| {
            for (key, value) in &known {
                obj.insert(key.clone(), value.clone());
            }
            Ok(())
        })
        .map_err(std::io::Error::other)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parity_and_guard_features_default_on_and_explicit_values_round_trip() {
        let cfg = FeaturesConfig::default();
        assert!(
            cfg.use_tauri_launcher,
            "owner-directed default-on (2026-12-14)"
        );
        assert!(cfg.accent_per_game);
        assert!(cfg.playtime_lastplayed);
        assert!(cfg.pin_collections);
        assert!(!cfg.images_per_slice, "opt-in: wheel artwork decode cost");
        assert!(cfg.hotkey_search);
        assert!(cfg.tray_single_instance);
        assert!(cfg.welcome_first_run);
        assert!(cfg.xinput);
        assert!(!cfg.themes_json);
        assert!(!cfg.cinematic_mode);
        assert!(!cfg.settings_export_import);
        assert!(cfg.guard_controls, "owner-approved default-on (2026-12-14)");
        assert!(cfg.global_hotkey.is_none());

        // Missing keys in an existing file take the same defaults.
        let from_empty: FeaturesConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(from_empty, cfg);

        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/features");
        let path = dir.join("features.json");
        let custom = FeaturesConfig {
            accent_per_game: true,
            playtime_lastplayed: false,
            hotkey_search: false,
            tray_single_instance: false,
            ..Default::default()
        };
        custom.save_to(&path).unwrap();
        let loaded = FeaturesConfig::load_from(&path);
        assert!(loaded.accent_per_game);
        assert!(loaded.use_tauri_launcher);
        // An explicit user opt-out must survive the round-trip unchanged.
        assert!(!loaded.playtime_lastplayed);
        assert!(!loaded.hotkey_search);
        assert!(!loaded.tray_single_instance);
        assert!(loaded.guard_controls);
        let _ = fs::remove_dir_all(&dir);
    }
}
