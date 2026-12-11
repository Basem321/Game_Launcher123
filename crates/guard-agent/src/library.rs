//! Read-only loader for RadialLauncher's `library.json` and optional user `guard.json`.

use crate::nt_path::nt_path_to_win32;
use crate::scorer::{ACTIVATION_THRESHOLD, START_DEBOUNCE, STOP_DEBOUNCE};
use radial_core::guard::{GuardProfiles, ProtectedList};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[path = "library_load.rs"]
mod load_impl;
use load_impl::read_capped;
pub use load_impl::{is_game_guard_enabled, is_tauri_launcher_enabled};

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
    pub fn from_library_file(path: &Path) -> Self {
        let Some(raw) = read_capped(path) else {
            return Self::default();
        };
        Self::from_library_json(&raw)
    }

    pub fn from_library_json(raw: &str) -> Self {
        let entries = if raw.trim_start_matches('\u{feff}').starts_with('{') {
            match serde_json::from_str::<LibraryV2Wrapper>(raw) {
                Ok(w) if w.schema == 2 => w.games,
                Ok(w) => {
                    eprintln!(
                        "guard-agent: library.json schema {} is not supported (expected 2); treating library as empty",
                        w.schema
                    );
                    Vec::new()
                }
                Err(error) => {
                    eprintln!("guard-agent: library.json could not be parsed ({error}); treating as empty");
                    Vec::new()
                }
            }
        } else {
            serde_json::from_str::<Vec<DetectedGameEntry>>(raw).unwrap_or_default()
        };
        if entries.is_empty() {
            return Self::default();
        }
        let mut out = Self::default();
        for entry in entries {
            // BUG-047: internet-shortcut entries (any source) carry the
            // browser/launcher icon exe in ExePath — never a game exe.
            let url_shortcut = entry.launch_target.as_deref().is_some_and(|target| {
                let lower = target.to_ascii_lowercase();
                lower.contains("://")
                    && (entry
                        .source
                        .as_deref()
                        .is_some_and(|source| source.eq_ignore_ascii_case("FolderScan"))
                        || lower.starts_with("http://")
                        || lower.starts_with("https://")
                        || lower.starts_with("file://"))
            });
            let exe_path = (!url_shortcut)
                .then_some(entry.exe_path.as_deref())
                .flatten();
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
                norm_path == normalized_dir || norm_path.starts_with(&format!("{normalized_dir}/"))
            });
        }
        false
    }

    pub fn is_manual_exe(&self, exe_name: &str) -> bool {
        self.manual_exes
            .contains(&ProtectedList::normalize_name(exe_name))
    }
}

pub fn load_user_prefs(path: &Path) -> UserGuardPrefs {
    read_capped(path)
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
    let Some(raw) = read_capped(path) else {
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
#[path = "library_tests.rs"]
mod tests;
