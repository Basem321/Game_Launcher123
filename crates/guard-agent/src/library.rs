//! Read-only loader for RadialLauncher's `library.json` and optional user `guard.json`.

use crate::nt_path::nt_path_to_win32;
use crate::scorer::{ACTIVATION_THRESHOLD, START_DEBOUNCE, STOP_DEBOUNCE};
use radial_core::guard::{GuardProfiles, ProtectedList};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_DETECT_DELAY: Duration = START_DEBOUNCE;
pub const DEFAULT_RESTORE_DELAY: Duration = STOP_DEBOUNCE;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DetectedGameEntry {
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    launch_target: Option<String>,
    #[serde(default)]
    install_dir: Option<String>,
    #[serde(default)]
    exe_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct LibraryV2Wrapper {
    schema: u32,
    #[serde(default)]
    games: Vec<DetectedGameEntry>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LauncherGuardToggle {
    #[serde(default)]
    game_guard_enabled: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UserGuardPrefs {
    pub profile: Option<String>,
    pub manual_exes: Vec<String>,
    pub first_run_shown: bool,
    pub launcher_exe: Option<String>,
    #[serde(default = "default_activation_threshold")]
    pub activation_threshold: u32,
    pub check_graphics_dll: bool,
}

fn default_activation_threshold() -> u32 {
    ACTIVATION_THRESHOLD
}

/// Known discovered game executables and install directories (read-only snapshot).
#[derive(Debug, Clone)]
pub struct KnownGames {
    pub exe_names: HashSet<String>,
    pub install_dirs: Vec<String>,
    pub manual_exes: HashSet<String>,
    pub activation_threshold: u32,
    pub check_graphics_dll: bool,
}

impl Default for KnownGames {
    fn default() -> Self {
        Self {
            exe_names: HashSet::new(),
            install_dirs: Vec::new(),
            manual_exes: HashSet::new(),
            activation_threshold: ACTIVATION_THRESHOLD,
            check_graphics_dll: false,
        }
    }
}

impl KnownGames {
    /// Loads `%APPDATA%\RadialLauncher\library.json` and `guard.json` without mutating them.
    pub fn load_default() -> Self {
        let Some(dir) = launcher_data_dir() else {
            return Self::default();
        };
        let mut out = Self::from_library_file(&dir.join("library.json"));
        let prefs = load_user_prefs(&dir.join("guard.json"));
        out.activation_threshold = prefs.activation_threshold.max(1);
        out.check_graphics_dll = prefs.check_graphics_dll;
        for exe in prefs.manual_exes {
            let norm = ProtectedList::normalize_name(&exe);
            if !norm.is_empty() {
                out.manual_exes.insert(norm);
            }
        }
        out
    }

    pub fn from_library_file(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::from_library_json(&raw)
    }

    pub fn from_library_json(raw: &str) -> Self {
        let entries = if raw.trim_start().starts_with('{') {
            serde_json::from_str::<LibraryV2Wrapper>(raw)
                .map(|w| if w.schema == 2 { w.games } else { Vec::new() })
                .unwrap_or_default()
        } else {
            serde_json::from_str::<Vec<DetectedGameEntry>>(raw).unwrap_or_default()
        };
        if entries.is_empty() {
            return Self::default();
        }
        let mut out = Self::default();
        for entry in entries {
            let url_shortcut = entry
                .source
                .as_deref()
                .is_some_and(|source| source.eq_ignore_ascii_case("FolderScan"))
                && entry
                    .launch_target
                    .as_deref()
                    .is_some_and(|target| target.contains("://"));
            let exe_path = (!url_shortcut).then_some(entry.exe_path.as_deref()).flatten();
            for p in [exe_path, entry.launch_target.as_deref()]
                .into_iter()
                .flatten()
            {
                if let Some(name) = extract_exe_name(p) {
                    out.exe_names.insert(name);
                }
            }
            if let Some(dir) = entry.install_dir {
                let norm = ProtectedList::normalize_path(&dir);
                if !norm.is_empty() {
                    out.install_dirs.push(norm);
                }
            }
        }
        out
    }

    pub fn is_discovered_exe(&self, exe_name: &str, full_path: Option<&str>) -> bool {
        let norm = ProtectedList::normalize_name(exe_name);
        if self.exe_names.contains(&norm) {
            return true;
        }
        if let Some(p) = full_path {
            let win32 = nt_path_to_win32(p);
            let norm_path = ProtectedList::normalize_path(&win32);
            return self.install_dirs.iter().any(|dir| {
                let normalized_dir = dir.trim_end_matches('/');
                norm_path == normalized_dir
                    || norm_path.starts_with(&format!("{normalized_dir}/"))
            });
        }
        false
    }

    pub fn is_manual_exe(&self, exe_name: &str) -> bool {
        self.manual_exes.contains(&ProtectedList::normalize_name(exe_name))
    }
}

pub fn load_user_prefs(path: &Path) -> UserGuardPrefs {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<UserGuardPrefs>(&s).ok())
        .unwrap_or_default()
}

pub fn launcher_data_dir() -> Option<PathBuf> {
    std::env::var_os("RADIAL_LAUNCHER_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .map(|p| p.join("RadialLauncher"))
        })
}

pub fn user_prefs_path() -> Option<PathBuf> {
    launcher_data_dir().map(|p| p.join("guard.json"))
}

/// Resolves profile timing from the service-owned `profiles.json`, falling
/// back to the documented 8s detect / 30s restore defaults.
pub fn profile_delays(profile: &str) -> (Duration, Duration) {
    let Some(dir) = guard_data_dir() else {
        return (DEFAULT_DETECT_DELAY, DEFAULT_RESTORE_DELAY);
    };
    profile_delays_from_file(&dir.join("profiles.json"), profile)
}

fn profile_delays_from_file(path: &Path, profile: &str) -> (Duration, Duration) {
    let defaults = (DEFAULT_DETECT_DELAY, DEFAULT_RESTORE_DELAY);
    let Ok(raw) = fs::read_to_string(path) else {
        return defaults;
    };
    let Ok(profiles) = serde_json::from_str::<GuardProfiles>(&raw) else {
        return defaults;
    };
    let Some(resolved) = profiles.resolve(profile) else {
        return defaults;
    };
    (
        Duration::from_secs(u64::from(resolved.detect_delay_s)),
        Duration::from_secs(u64::from(resolved.restore_delay_s)),
    )
}

/// Returns `%ProgramData%\RadialGuard` (or `RADIAL_GUARD_DATA_DIR` when set).
pub fn guard_data_dir() -> Option<PathBuf> {
    std::env::var_os("RADIAL_GUARD_DATA_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("ProgramData")
                .map(PathBuf::from)
                .or_else(|| Some(PathBuf::from(r"C:\ProgramData")))
                .map(|p| p.join("RadialGuard"))
        })
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct FeaturesToggle {
    use_tauri_launcher: bool,
}

pub fn is_tauri_launcher_enabled() -> bool {
    let Some(dir) = launcher_data_dir() else {
        return false;
    };
    fs::read_to_string(dir.join("features.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<FeaturesToggle>(&raw).ok())
        .is_some_and(|f| f.use_tauri_launcher)
}

pub fn is_game_guard_enabled() -> bool {
    let Some(dir) = launcher_data_dir() else {
        return false;
    };
    fs::read_to_string(dir.join("settings.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<LauncherGuardToggle>(&raw).ok())
        .is_some_and(|cfg| cfg.game_guard_enabled)
}

fn extract_exe_name(path_or_uri: &str) -> Option<String> {
    let trimmed = path_or_uri.trim();
    if trimmed.is_empty() || trimmed.contains("://") {
        return None;
    }
    if trimmed.to_ascii_lowercase().ends_with(".exe") {
        let norm = ProtectedList::normalize_name(trimmed);
        (!norm.is_empty()).then_some(norm)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_csharp_library_json_v2_and_v1_and_ignores_uris() {
        let v1_json = r#"[
            {
                "Name": "Game One",
                "Source": "Steam",
                "LaunchTarget": "steam://rungameid/100001",
                "InstallDir": "C:\\Games\\Game One",
                "ExePath": "C:\\Games\\Game One\\GameOne.exe"
            }
        ]"#;
        let games = KnownGames::from_library_json(v1_json);
        assert!(games.is_discovered_exe("GameOne.exe", None));
        assert!(games.is_discovered_exe("CrashHandler64.exe", Some("C:/Games/Game One/CrashHandler64.exe")));
        assert!(!games.is_discovered_exe("chrome.exe", None));

        let v2_json = r#"{
            "schema": 2,
            "generatedAt": "2026-12-02T00:00:00Z",
            "games": [
                {
                    "Name": "Game Two",
                    "Source": "FolderScan",
                    "LaunchTarget": "C:\\Games\\Game Two\\GameTwo.exe",
                    "InstallDir": "C:\\Games\\Game Two",
                    "ExePath": "C:\\Games\\Game Two\\GameTwo.exe"
                }
            ]
        }"#;
        let games_v2 = KnownGames::from_library_json(v2_json);
        assert!(games_v2.is_discovered_exe("GameTwo.exe", None));
        assert!(games_v2.is_discovered_exe("Other.exe", Some("C:/Games/Game Two/Other.exe")));
        assert!(!games_v2.is_discovered_exe("Other.exe", Some("C:/Games/Game Two Backup/Other.exe")));
    }

    #[test]
    fn library_v2_requires_the_supported_schema_version() {
        let games = r#"[{"Name":"Game","InstallDir":"C:\\Games\\Game","ExePath":"C:\\Games\\Game\\Game.exe"}]"#;
        assert!(KnownGames::from_library_json(&format!(r#"{{"schema":1,"games":{games}}}"#))
            .exe_names
            .is_empty());
        assert!(KnownGames::from_library_json(&format!(r#"{{"games":{games}}}"#))
            .exe_names
            .is_empty());
    }

    #[test]
    fn url_shortcut_icon_executable_is_not_treated_as_a_game_executable() {
        let raw = r#"[{"Name":"Game","Source":"FolderScan","LaunchTarget":"steam://rungameid/1001","ExePath":"C:\\Program Files\\Steam\\Steam.exe"}]"#;
        let games = KnownGames::from_library_json(raw);
        assert!(!games.is_discovered_exe("Steam.exe", None));
    }

    #[test]
    fn profile_delays_come_from_resolved_profiles_file() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("guard-profile-delays-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("profiles.json");
        fs::write(
            &path,
            r#"{
                "profiles": {
                    "base": {
                        "detect_delay_s": 3,
                        "restore_delay_s": 12
                    },
                    "quick": {
                        "inherits": "base",
                        "detect_delay_s": 1,
                        "restore_delay_s": 30
                    }
                }
            }"#,
        )
        .unwrap();

        assert_eq!(
            profile_delays_from_file(&path, "quick"),
            (Duration::from_secs(1), Duration::from_secs(30))
        );
        assert_eq!(
            profile_delays_from_file(&path, "base"),
            (Duration::from_secs(3), Duration::from_secs(12))
        );
        assert_eq!(
            profile_delays_from_file(&path, "missing"),
            (DEFAULT_DETECT_DELAY, DEFAULT_RESTORE_DELAY)
        );

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn launcher_data_dir_respects_env_override() {
        let prev = std::env::var_os("RADIAL_LAUNCHER_DATA_DIR");
        std::env::remove_var("RADIAL_LAUNCHER_DATA_DIR");
        let default_dir = launcher_data_dir().unwrap();
        assert!(default_dir.ends_with("RadialLauncher"));

        let custom = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit/custom-launcher");
        std::env::set_var("RADIAL_LAUNCHER_DATA_DIR", &custom);
        assert_eq!(launcher_data_dir().unwrap(), custom);

        if let Some(val) = prev {
            std::env::set_var("RADIAL_LAUNCHER_DATA_DIR", val);
        } else {
            std::env::remove_var("RADIAL_LAUNCHER_DATA_DIR");
        }
    }
}
