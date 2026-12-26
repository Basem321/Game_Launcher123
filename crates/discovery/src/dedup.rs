//! Source-priority deduplication matching the established merge-and-dedup contract.

use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use std::collections::HashMap;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86,
    FOLDERID_PublicDesktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
};

pub fn source_priority(source: &str) -> u8 {
    match source.to_ascii_lowercase().as_str() {
        "steam" => 0,
        "epic" => 1,
        "gog" => 2,
        "xbox" => 3,
        "ea" => 4,
        "ubisoft" => 5,
        "battle.net" => 6,
        "registry" => 7,
        "folderscan" => 8,
        "manual" => 9,
        _ => 99,
    }
}

pub fn is_official_store(source: &str) -> bool {
    matches!(
        source.to_ascii_lowercase().as_str(),
        "steam" | "epic" | "gog" | "xbox" | "ea" | "ubisoft" | "battle.net"
    )
}

/// BUG-081: known-folder COM lookups run once per process, not per
/// candidate directory.
fn known_folder_paths() -> &'static Vec<String> {
    static KNOWN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    KNOWN.get_or_init(|| {
        [
            known_folder(&FOLDERID_Desktop),
            known_folder(&FOLDERID_PublicDesktop),
            known_folder(&FOLDERID_Documents),
            known_folder(&FOLDERID_ProgramFiles),
            known_folder(&FOLDERID_ProgramFilesX86),
        ]
        .into_iter()
        .flatten()
        .collect()
    })
}

fn is_common_folder(norm_dir: &str) -> bool {
    if norm_dir.trim().is_empty() || norm_dir.encode_utf16().count() <= 3 {
        return true;
    }

    if known_folder_paths()
        .iter()
        .any(|path| path.eq_ignore_ascii_case(norm_dir))
    {
        return true;
    }

    norm_dir.ends_with("\\games")
        || norm_dir.ends_with("\\steamlibrary")
        || norm_dir.ends_with("\\steamapps\\common")
}

fn known_folder(folder_id: &windows::core::GUID) -> Option<String> {
    let path = unsafe { SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None) }.ok()?;
    let value = unsafe { path.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(path.0.cast())) };
    value.map(|value| value.trim_end_matches(['\\', '/']).to_lowercase())
}

/// Merges and deduplicates discovered games across all providers in priority order.
pub fn merge_and_dedup(results: &[Vec<DetectedGame>]) -> Vec<DetectedGame> {
    merge_and_dedup_with_diagnostics(results).0
}

pub fn merge_and_dedup_with_diagnostics(
    results: &[Vec<DetectedGame>],
) -> (Vec<DetectedGame>, Vec<String>) {
    let mut all: Vec<DetectedGame> = results
        .iter()
        .flat_map(|r| r.iter())
        .filter(|g| {
            !g.name.trim().is_empty()
                && !radial_core::naming::is_own_launcher_entry(
                    &g.name,
                    &g.install_dir,
                    &g.exe_path,
                    &g.launch_target,
                )
                && !radial_core::naming::is_excluded_non_game_app(
                    &g.name,
                    &g.exe_path,
                    &g.install_dir,
                )
        })
        .cloned()
        .collect();
    all.sort_by_key(|g| source_priority(&g.source));

    fn norm_path_key(raw: &str) -> String {
        // BUG-065: trailing-slash-insensitive comparison key.
        raw.trim()
            .trim_end_matches(['\\', '/'])
            .replace('\\', "/")
            .to_ascii_lowercase()
    }

    fn backfill_steam_app_id(deduped: &mut [DetectedGame], idx: usize, from: &DetectedGame) {
        let app_id = from.steam_app_id.trim();
        if app_id.is_empty() || app_id == "480" || !app_id.bytes().all(|b| b.is_ascii_digit()) {
            return;
        }
        if deduped[idx].steam_app_id.trim().is_empty() {
            deduped[idx].steam_app_id = app_id.to_owned();
        }
    }

    // Indices into `deduped` so dominated duplicates can backfill a missing
    // verified `steam_app_id` onto the kept holder (enables Steam portrait art).
    let mut deduped: Vec<DetectedGame> = Vec::new();
    let mut seen_unique_ids: HashMap<String, usize> = HashMap::new();
    let mut seen_exe_paths: HashMap<String, usize> = HashMap::new();
    let mut seen_install_dirs: HashMap<String, usize> = HashMap::new();
    // BUG-064/065: names map to ALL kept holders, and markers are only
    // recorded for KEPT games (no ghost markers from dominated games).
    let mut seen_names: HashMap<String, Vec<usize>> = HashMap::new();
    let mut diagnostics = Vec::new();

    for game in all {
        if game.name.trim().is_empty() {
            continue;
        }
        if !game.unique_id.is_empty() {
            let key = game.unique_id.to_lowercase();
            if let Some(&idx) = seen_unique_ids.get(&key) {
                backfill_steam_app_id(&mut deduped, idx, &game);
                continue;
            }
        }

        let mut dominated = false;
        let mut holder: Option<usize> = None;
        let mut pending_exe: Option<String> = None;
        let mut pending_dir: Option<String> = None;

        if !game.exe_path.trim().is_empty() {
            let norm_exe = game.exe_path.trim().to_lowercase();
            if let Some(&idx) = seen_exe_paths.get(&norm_exe) {
                dominated = true;
                holder = Some(idx);
            } else {
                pending_exe = Some(norm_exe);
            }
        }

        if !dominated && !game.install_dir.trim().is_empty() {
            let norm_dir = norm_path_key(&game.install_dir);
            if !is_common_folder(&norm_dir) {
                if let Some(&idx) = seen_install_dirs.get(&norm_dir) {
                    let existing = &deduped[idx];
                    if NameNormalizer::are_same_game(&game.name, &existing.name)
                        || game.source.eq_ignore_ascii_case("Registry")
                        || game.source.eq_ignore_ascii_case("FolderScan")
                    {
                        dominated = true;
                        holder = Some(idx);
                    }
                } else {
                    pending_dir = Some(norm_dir);
                }
            }
        }

        let norm_name = NameNormalizer::normalize(&game.name);
        if !dominated && !norm_name.is_empty() {
            if let Some(existing_list) = seen_names.get(&norm_name) {
                for &idx in existing_list {
                    let existing = &deduped[idx];
                    let g_id = game.steam_app_id.parse::<i64>().unwrap_or(0);
                    let e_id = existing.steam_app_id.parse::<i64>().unwrap_or(0);
                    let has_distinct_steam_id = g_id > 0 && e_id > 0 && g_id != e_id;

                    let distinct_official = is_official_store(&game.source)
                        && is_official_store(&existing.source)
                        && !game.source.eq_ignore_ascii_case(&existing.source)
                        && norm_path_key(&game.install_dir) != norm_path_key(&existing.install_dir)
                        && norm_path_key(&game.launch_target)
                            != norm_path_key(&existing.launch_target);

                    if has_distinct_steam_id || distinct_official {
                        diagnostics.push(format!(
                            "possible duplicate: '{}' ({}, {}) and '{}' ({}, {}) share the normalized title but are kept as distinct entries (no merge)",
                            game.name, game.source, game.unique_id, existing.name, existing.source, existing.unique_id
                        ));
                    } else {
                        dominated = true;
                        holder = Some(idx);
                        diagnostics.push(format!(
                            "possible duplicate: '{}' ({}, {}) resolved to the same identity as '{}' ({}, {}); kept '{}' only",
                            game.name, game.source, game.unique_id, existing.name, existing.source, existing.unique_id, existing.name
                        ));
                        break;
                    }
                }
            }
        }

        if !dominated {
            // Record markers only now that the game is kept (BUG-064).
            let idx = deduped.len();
            if !game.unique_id.is_empty() {
                seen_unique_ids.insert(game.unique_id.to_lowercase(), idx);
            }
            if let Some(norm_exe) = pending_exe {
                seen_exe_paths.insert(norm_exe, idx);
            }
            if let Some(norm_dir) = pending_dir {
                seen_install_dirs.insert(norm_dir, idx);
            }
            if !norm_name.is_empty() {
                seen_names.entry(norm_name).or_default().push(idx);
            }
            deduped.push(game);
        } else if let Some(idx) = holder {
            backfill_steam_app_id(&mut deduped, idx, &game);
        }
    }

    (deduped, diagnostics)
}

#[cfg(test)]
#[path = "dedup_tests.rs"]
mod tests;
