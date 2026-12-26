//! Path filters, dynamic game-evidence selection, and ShellLink scanning for
//! `FolderScanProvider`.

use crate::evidence::{inspect_install, GameEvidence};
use crate::providers::common::{
    game, is_helper_exe, is_own_launcher_path, is_publisher_stub_shortcut, path_string,
};
use radial_core::models::DetectedGame;
use radial_core::naming::{NameCleaner, NameNormalizer};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) fn child_exes(root: &Path, depth: usize, cancel: &AtomicBool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.filter_map(Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                return found;
            }
            let path = entry.path();
            if path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                found.push(path);
            } else if depth > 0 && path.is_dir() {
                let dir_name = path.file_name().and_then(|v| v.to_str()).unwrap_or("");
                // Do not skip "bin" inside a game install tree (e.g. Cyberpunk 2077\bin\x64\).
                if dir_name.eq_ignore_ascii_case("bin") || !is_excluded(dir_name) {
                    found.extend(child_exes(&path, depth - 1, cancel));
                }
            }
        }
    }
    found
}

fn normalize_name(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct CandidateRank {
    local_score: u32,
    strong: bool,
    local_game: bool,
    name_match: bool,
    shallowness: usize,
    size: u64,
}

/// Pick the executable in `dir` that is actually a game, ranking candidates by
/// dynamic install-tree evidence rather than by name alone. This prevents
/// bonus/artbook Unity apps or helper binaries from beating the real game exe.
pub(super) fn select_verified_game_exe(
    dir: &Path,
    preferred_name: Option<&str>,
    cancel: &AtomicBool,
) -> Option<PathBuf> {
    let root_evidence = inspect_install(dir);
    let preferred = preferred_name.map(normalize_name).unwrap_or_default();
    let mut cache: HashMap<PathBuf, GameEvidence> = HashMap::new();
    let mut best: Option<(PathBuf, CandidateRank)> = None;
    for candidate in child_exes(dir, 2, cancel) {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if is_helper_exe(&candidate) {
            continue;
        }
        let Some(parent) = candidate.parent() else {
            continue;
        };
        let local = *cache
            .entry(parent.to_path_buf())
            .or_insert_with(|| inspect_install(parent));
        let effective = if local.is_game() {
            local
        } else if root_evidence.is_game() {
            root_evidence
        } else {
            continue;
        };
        let stem = candidate
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        let normalized_stem = normalize_name(stem);
        let name_match = !preferred.is_empty() && normalized_stem.starts_with(&preferred);
        let depth = candidate
            .strip_prefix(dir)
            .map(|relative| relative.components().count().saturating_sub(1))
            .unwrap_or(99);
        let size = candidate.metadata().map(|meta| meta.len()).unwrap_or(0);
        let score = CandidateRank {
            local_score: local.score,
            strong: effective.strong,
            local_game: local.is_game(),
            name_match,
            shallowness: usize::MAX - depth,
            size,
        };
        if best
            .as_ref()
            .is_none_or(|(_, best_score)| score > *best_score)
        {
            best = Some((candidate, score));
        }
    }
    best.map(|(path, _)| path)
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
    let lower = name.to_ascii_lowercase();
    name.is_empty()
        || name.starts_with('$')
        || name.starts_with('.')
        || matches!(
            lower.as_str(),
            "radiallauncher" | "radial launcher" | "radialguard"
        )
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

fn is_common_root(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "program files"
            | "program files (x86)"
            | "programdata"
            | "windows"
            | "users"
            | "appdata"
            | "local"
            | "roaming"
            | "programs"
            | "desktop"
            | "documents"
    )
}

/// A shortcut target is a game only when its own directory carries positive
/// game evidence. Ancestors are not inspected: a parent such as a publisher
/// folder can contain unrelated games and would misclassify app shortcuts.
pub(super) fn shortcut_has_game_evidence(target: &Path) -> bool {
    target
        .parent()
        .is_some_and(|dir| !is_common_root(dir) && inspect_install(dir).is_game())
}

pub(super) fn scan_lnk(
    path: &Path,
    games: &mut Vec<DetectedGame>,
    seen: &mut Vec<String>,
    cancel: &AtomicBool,
) {
    let Some(name) = path.file_stem().and_then(|value| value.to_str()) else {
        return;
    };
    if cancel.load(Ordering::Relaxed) {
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
    let install_dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
    let install = path_string(&install_dir);
    let lnk_str = path_string(path);
    if is_own_launcher_path(name, &install, &path_string(&target), &lnk_str) {
        return;
    }
    // Publisher prelaunch stub: substitute the real exe in the install tree.
    let is_stub = is_publisher_stub_shortcut(name, &target);
    let (resolved_name, resolved_exe, uid_prefix, launch_target) = if is_stub {
        if is_unc || !shortcut_has_game_evidence(&target) {
            return;
        }
        let dir_name = install_dir
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or(name);
        let Some(real_exe) = select_verified_game_exe(&install_dir, Some(dir_name), cancel) else {
            return;
        };
        let real_str = path_string(&real_exe);
        if is_own_launcher_path(dir_name, &install, &real_str, &real_str) {
            return;
        }
        (dir_name.to_owned(), real_str.clone(), "FS", real_str)
    } else {
        if is_helper_exe(&target) {
            return;
        }
        let target_lower = path_string(&target).replace('/', "\\").to_ascii_lowercase();
        if target_lower.contains("\\windows\\") || !shortcut_has_game_evidence(&target) {
            return;
        }
        (name.to_owned(), path_string(&target), "LNK", lnk_str)
    };
    if radial_core::naming::is_excluded_non_game_app(&resolved_name, &resolved_exe, &install) {
        return;
    }
    let clean = NameCleaner::clean(&resolved_name);
    let clean = if clean.trim().is_empty() {
        resolved_name.as_str()
    } else {
        clean.as_str()
    };
    let display = crate::providers::exe_info::refine_short_name(clean, &install, &resolved_exe);
    let uid = format!("{uid_prefix}_{}", NameNormalizer::normalize(clean));
    if seen.iter().any(|value| value.eq_ignore_ascii_case(&uid)) {
        return;
    }
    seen.push(uid.clone());
    let mut found = game(
        &display,
        "FolderScan",
        &launch_target,
        &install,
        &resolved_exe,
        "",
        &uid,
    );
    found.raw_name = Some(resolved_name);
    games.push(found);
}
