//! Path filters and known-folder helpers for `FolderScanProvider`.

use crate::providers::common::{game, path_string};
use radial_core::models::DetectedGame;
use radial_core::naming::{NameCleaner, NameNormalizer};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub(super) fn child_exes(
    root: &Path,
    depth: usize,
    cancel: &std::sync::atomic::AtomicBool,
) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.filter_map(Result::ok) {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return found;
            }
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                found.push(path);
            } else if depth > 0
                && path.is_dir()
                && !is_excluded(path.file_name().and_then(|v| v.to_str()).unwrap_or(""))
            {
                found.extend(child_exes(&path, depth - 1, cancel));
            }
        }
    }
    found
}

/// A Desktop folder that is not a named game container only counts as a
/// single-game folder when its executable actually resembles the folder
/// name (shared significant token). This keeps personal folders that merely
/// contain an installer or utility exe from becoming bogus game entries,
/// while container children (scanned via their parent container) are not
/// subject to this gate.
pub(super) fn exe_resembles_folder(folder_raw: &str, exe: &Path) -> bool {
    // Generic personal folders are never single-game folders, whatever exe
    // happens to sit inside them.
    let joined: String = folder_raw
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    if [
        "downloads",
        "documents",
        "pictures",
        "music",
        "videos",
        "desktop",
        "home",
        "files",
        "stuff",
        "newfolder",
    ]
    .contains(&joined.as_str())
    {
        return false;
    }
    fn tokens(value: &str) -> Vec<String> {
        let mut tokens = Vec::new();
        let mut current = String::new();
        let flush = |current: &mut String, tokens: &mut Vec<String>| {
            if !current.is_empty() {
                tokens.push(std::mem::take(current));
            }
        };
        for ch in value.chars() {
            if ch.is_alphanumeric() {
                // Split letter/digit boundaries so "CP2077" -> ["cp", "2077"]
                // and "Cyberpunk2077" shares the "2077" token.
                let boundary = match (current.chars().last(), ch) {
                    (Some(prev), _) if prev.is_alphabetic() && ch.is_numeric() => true,
                    (Some(prev), _) if prev.is_numeric() && ch.is_alphabetic() => true,
                    _ => false,
                };
                if boundary {
                    flush(&mut current, &mut tokens);
                }
                current.extend(ch.to_lowercase());
            } else {
                flush(&mut current, &mut tokens);
            }
        }
        flush(&mut current, &mut tokens);
        tokens.retain(|token| {
            token.len() >= 3 || (token.len() >= 2 && token.chars().all(|c| c.is_numeric()))
        });
        tokens
    }
    let stem = exe.file_stem().and_then(|v| v.to_str()).unwrap_or_default();
    let folder_tokens = tokens(folder_raw);
    let exe_tokens = tokens(stem);
    folder_tokens.iter().any(|folder| {
        exe_tokens.iter().any(|exe_token| {
            folder == exe_token
                || folder.contains(exe_token.as_str())
                || exe_token.contains(folder.as_str())
        })
    })
}

pub(super) fn is_game_container(name: &str) -> bool {
    [
        "game",
        "games",
        "gaming",
        "steamlibrary",
        "xboxgames",
        "pc games",
        "my games",
    ]
    .iter()
    .any(|container| name.eq_ignore_ascii_case(container))
}

pub(super) fn push_unique_dir(list: &mut Vec<PathBuf>, dir: PathBuf) {
    let norm = dir.to_string_lossy().to_ascii_lowercase();
    if !list
        .iter()
        .any(|existing| existing.to_string_lossy().to_ascii_lowercase() == norm)
    {
        list.push(dir);
    }
}

pub(super) fn known_folder_path(folder_id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    let raw = unsafe { SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None) }.ok()?;
    let mut len = 0usize;
    unsafe {
        while *raw.0.add(len) != 0 {
            len += 1;
        }
        let path = String::from_utf16_lossy(std::slice::from_raw_parts(raw.0, len));
        CoTaskMemFree(Some(raw.0.cast()));
        (!path.trim().is_empty()).then(|| PathBuf::from(path))
    }
}

pub(super) fn is_excluded(name: &str) -> bool {
    name.is_empty()
        || name.starts_with('$')
        || name.starts_with('.')
        || name.to_ascii_lowercase().starts_with("radiallauncher")
        || [
            "Windows",
            "System32",
            "ProgramData",
            "node_modules",
            "bin",
            "obj",
            "build",
            "dist",
            "Temp",
            "Recovery",
        ]
        .iter()
        .any(|value| value.eq_ignore_ascii_case(name))
}

pub(super) fn is_excluded_shortcut(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(" studio")
        || excluded_shortcut_names().contains(&name.to_lowercase())
}

#[derive(Deserialize)]
struct NameFilters {
    #[serde(default, rename = "ExcludedShortcutNames")]
    excluded_shortcut_names: Vec<String>,
}

fn excluded_shortcut_names() -> &'static std::collections::HashSet<String> {
    static FILTERS: OnceLock<std::collections::HashSet<String>> = OnceLock::new();
    FILTERS.get_or_init(|| {
        serde_json::from_str::<NameFilters>(include_str!(
            "../../../../assets/data/name_filters.json"
        ))
        .map(|filters| {
            filters
                .excluded_shortcut_names
                .into_iter()
                .map(|name| name.to_lowercase())
                .collect()
        })
        .unwrap_or_default()
    })
}

pub(super) fn scan_lnk(path: &Path, games: &mut Vec<DetectedGame>, seen: &mut Vec<String>) {
    let Some(name) = path.file_stem().and_then(|value| value.to_str()) else {
        return;
    };
    if is_excluded_shortcut(name) {
        return;
    }
    let Some(target) = crate::providers::lnk::target(path) else {
        return;
    };
    // BUG-068/069: exe targets only; UNC skips the is_file probe
    // (dead shares hang on SMB timeouts) but keeps the ext check.
    let is_unc = path_string(&target).starts_with("\\\\");
    if !target
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        || (!is_unc && !target.is_file())
    {
        return;
    }
    // Normalize separators so the forward-slash spelling cannot bypass.
    let target_lower = path_string(&target).replace('/', "\\").to_ascii_lowercase();
    if target_lower.contains("\\windows\\") {
        return;
    }
    let clean = NameCleaner::clean(name);
    let clean = if clean.trim().is_empty() {
        name
    } else {
        &clean
    };
    let uid = format!("LNK_{}", NameNormalizer::normalize(clean));
    if seen.iter().any(|value| value.eq_ignore_ascii_case(&uid)) {
        return;
    }
    let exe = path_string(&target);
    let install = target.parent().map(path_string).unwrap_or_default();
    seen.push(uid.clone());
    let mut found = game(
        clean,
        "FolderScan",
        &path_string(path),
        &install,
        &exe,
        "",
        &uid,
    );
    found.raw_name = Some(name.to_owned());
    games.push(found);
}
