//! Read-only loader for RadialLauncher's `library.json` and optional user `guard.json`.

use radial_core::guard::ProtectedList;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DetectedGameEntry {
    #[serde(default)]
    launch_target: Option<String>,
    #[serde(default)]
    install_dir: Option<String>,
    #[serde(default)]
    exe_path: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct UserGuardPrefs {
    pub profile: Option<String>,
    pub manual_exes: Vec<String>,
    pub first_run_shown: bool,
    pub launcher_exe: Option<String>,
}

/// Known discovered game executables and install directories (read-only snapshot).
#[derive(Debug, Clone, Default)]
pub struct KnownGames {
    pub exe_names: HashSet<String>,
    pub install_dirs: Vec<String>,
    pub manual_exes: HashSet<String>,
}

impl KnownGames {
    /// Loads `%APPDATA%\RadialLauncher\library.json` and `guard.json` without mutating them.
    pub fn load_default() -> Self {
        let Some(dir) = launcher_data_dir() else {
            return Self::default();
        };
        let mut out = Self::from_library_file(&dir.join("library.json"));
        let prefs = load_user_prefs(&dir.join("guard.json"));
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
        let Ok(entries) = serde_json::from_str::<Vec<DetectedGameEntry>>(raw) else {
            return Self::default();
        };
        let mut out = Self::default();
        for entry in entries {
            for p in [entry.exe_path.as_deref(), entry.launch_target.as_deref()]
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
            let norm_path = ProtectedList::normalize_path(p);
            return self
                .install_dirs
                .iter()
                .any(|d| norm_path.starts_with(d.as_str()));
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
    fn parses_csharp_library_json_and_ignores_uris() {
        let json = r#"[
            {
                "Name": "Game One",
                "Source": "Steam",
                "LaunchTarget": "steam://rungameid/100001",
                "InstallDir": "C:\\Games\\Game One",
                "ExePath": "C:\\Games\\Game One\\GameOne.exe"
            }
        ]"#;
        let games = KnownGames::from_library_json(json);
        assert!(games.is_discovered_exe("GameOne.exe", None));
        assert!(games.is_discovered_exe("CrashHandler64.exe", Some("C:/Games/Game One/CrashHandler64.exe")));
        assert!(!games.is_discovered_exe("chrome.exe", None));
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
