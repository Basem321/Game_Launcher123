//! Shared folder roots for companion install-folder classification.
//!
//! Known folders come from `SHGetKnownFolderPath` (follows moved or redirected
//! folders such as OneDrive Desktop/Documents), plus default profile fallbacks,
//! Program Files/ProgramData, Steam library containers (`steamapps`,
//! `steamapps\common`) and Epic manifest install containers. Cached once per
//! process; pure name-based rules live in `radial_core::naming`.

use std::path::PathBuf;
use std::sync::OnceLock;

pub(crate) fn shared_folder_roots() -> &'static [String] {
    static ROOTS: OnceLock<Vec<String>> = OnceLock::new();
    ROOTS.get_or_init(collect)
}

fn collect() -> Vec<String> {
    let mut roots: Vec<PathBuf> = Vec::new();
    push_known_folders(&mut roots);
    push_env_fallbacks(&mut roots);
    push_steam_roots(&mut roots);
    push_epic_roots(&mut roots);
    roots.sort();
    roots.dedup();
    roots
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn push_known_folders(roots: &mut Vec<PathBuf>) {
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Profile,
        FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
    };
    for fid in [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Profile,
        FOLDERID_ProgramFiles,
        FOLDERID_ProgramFilesX86,
    ] {
        // Process-lifetime cache: one small path buffer per known folder.
        if let Ok(pw) = unsafe { SHGetKnownFolderPath(&fid, KF_FLAG_DEFAULT, None) } {
            if let Ok(s) = unsafe { pw.to_string() } {
                if !s.trim().is_empty() {
                    roots.push(PathBuf::from(s));
                }
            }
        }
    }
}

fn push_env_fallbacks(roots: &mut Vec<PathBuf>) {
    for key in [
        "USERPROFILE",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ] {
        if let Ok(v) = std::env::var(key) {
            if !v.trim().is_empty() {
                roots.push(PathBuf::from(v));
            }
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        for sub in ["Desktop", "Downloads", "Documents"] {
            roots.push(PathBuf::from(&profile).join(sub));
        }
    }
}

fn push_steam_roots(roots: &mut Vec<PathBuf>) {
    for lib in radial_discovery::providers::steam_library_roots() {
        roots.push(lib.join("steamapps"));
        roots.push(lib.join("steamapps").join("common"));
    }
}

fn push_epic_roots(roots: &mut Vec<PathBuf>) {
    let Ok(program_data) = std::env::var("ProgramData") else {
        return;
    };
    let dir = PathBuf::from(program_data)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.path().extension().and_then(|s| s.to_str()) != Some("item") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        if let Some(loc) = value.get("InstallLocation").and_then(|v| v.as_str()) {
            if let Some(parent) = PathBuf::from(loc.trim()).parent() {
                roots.push(parent.to_path_buf());
            }
        }
    }
}
