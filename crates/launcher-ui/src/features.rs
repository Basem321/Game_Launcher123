use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

/// Feature flags persisted in `%APPDATA%\RadialLauncher\features.json`.
///
/// Nine core flags are LOCKED ON (owner direction 2026-12-14): no user
/// setting — Settings UI toggles (not rendered for them), a hand-edited
/// `features.json`, or imported values — can turn them off.
/// `lock_core_flags` enforces this on both load and save:
/// `use_tauri_launcher`, `accent_per_game`, `playtime_lastplayed`,
/// `pin_collections`, `hotkey_search`, `tray_single_instance`,
/// `welcome_first_run`, `xinput`, and `guard_controls`.
///
/// `guard_controls` gates interactive Guard mutations (start, restore,
/// protect, profile) so the Guard can be started/stopped from the app at
/// any time; Stop (Off/rollback) is deliberately never gated.
///
/// The remaining opt-in flags stay `false`: `images_per_slice`
/// (artwork decode cost on the animated wheel), `themes_json`
/// (power-user theme overrides), `cinematic_mode` (pure cosmetic
/// preference), `settings_export_import` (file import/export surface),
/// and `network_path_engine` (explicit user-mode Network Path
/// configuration/simulation/route ownership; rollback and read-only
/// diagnostics remain available when off). Explicit saved values are
/// respected.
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
    pub network_path_engine: bool,
    /// Opt-in for the authenticated remote relay handshake/measurement
    /// features (import link, confirm fingerprint, test, A/B measurement).
    /// Default off; never enabled automatically by the main switch.
    pub lower_ping_remote: bool,
    /// Opt-in for Wintun IPv4 UDP traffic steering through the elevated
    /// `lower-ping-helper` (bundled signed Wintun DLL). Default off; the
    /// helper is only started on demand and removes its owned routes on
    /// stop, crash recovery, or fail-open.
    pub lower_ping_steering: bool,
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
            network_path_engine: false,
            lower_ping_remote: false,
            lower_ping_steering: false,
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

    /// Locked core flags: always `true`, whatever the file or caller
    /// says (owner direction 2026-12-14). Applied on load and save so a
    /// hand-edited `features.json` or stale settings payload cannot
    /// disable them; the Settings UI renders no toggles for them.
    pub(crate) fn lock_core_flags(&mut self) {
        self.use_tauri_launcher = true;
        self.accent_per_game = true;
        self.playtime_lastplayed = true;
        self.pin_collections = true;
        self.hotkey_search = true;
        self.tray_single_instance = true;
        self.welcome_first_run = true;
        self.xinput = true;
        self.guard_controls = true;
    }

    pub fn load_from(path: &Path) -> Self {
        let mut cfg: Self = fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        cfg.lock_core_flags();
        cfg
    }

    #[cfg(test)]
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        // BUG-090: field-scoped merge through the shared atomic store so
        // unknown/future keys survive and a corrupt file is preserved
        // rather than silently replaced. Locked core flags are forced on
        // by `save_all_to`.
        self.save_all_to(path)
            .map(|_| ())
            .map_err(std::io::Error::other)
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
        assert!(
            !cfg.network_path_engine,
            "opt-in: explicit Network Path controls"
        );
        assert!(!cfg.lower_ping_remote, "opt-in: remote relay features");
        assert!(!cfg.lower_ping_steering, "opt-in: steering reserved");
        assert!(cfg.guard_controls, "owner-approved default-on (2026-12-14)");
        assert!(cfg.global_hotkey.is_none());

        // Missing keys in an existing file take the same defaults.
        let from_empty: FeaturesConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(from_empty, cfg);

        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-ui/features");
        let path = dir.join("features.json");
        // Locked core flags: saved/hand-set `false` values are forced
        // back to `true` on save and load. Opt-in flags round-trip.
        let custom = FeaturesConfig {
            playtime_lastplayed: false,
            guard_controls: false,
            images_per_slice: true,
            cinematic_mode: true,
            network_path_engine: true,
            ..Default::default()
        };
        custom.save_to(&path).unwrap();
        let loaded = FeaturesConfig::load_from(&path);
        assert!(loaded.playtime_lastplayed, "locked core flag forced on");
        assert!(loaded.guard_controls, "locked core flag forced on");
        assert!(loaded.images_per_slice, "opt-in flag round-trips");
        assert!(loaded.cinematic_mode, "opt-in flag round-trips");
        assert!(loaded.network_path_engine, "opt-in flag round-trips");
        // A hand-edited file cannot disable locked flags either.
        fs::write(&path, r#"{"guard_controls":false,"xinput":false}"#).unwrap();
        let hand_edited = FeaturesConfig::load_from(&path);
        assert!(hand_edited.guard_controls && hand_edited.xinput);
        let _ = fs::remove_dir_all(&dir);
    }
}
