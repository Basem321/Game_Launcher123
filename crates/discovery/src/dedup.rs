//! Source-priority deduplication matching C# `GameDiscoveryService.MergeAndDedup`.

use radial_core::models::DetectedGame;
use radial_core::naming::NameNormalizer;
use std::collections::{hash_map::Entry, HashMap, HashSet};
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

fn is_common_folder(norm_dir: &str) -> bool {
    if norm_dir.trim().is_empty() || norm_dir.encode_utf16().count() <= 3 {
        return true;
    }

    let known_paths = [
        known_folder(&FOLDERID_Desktop),
        known_folder(&FOLDERID_PublicDesktop),
        known_folder(&FOLDERID_Documents),
        known_folder(&FOLDERID_ProgramFiles),
        known_folder(&FOLDERID_ProgramFilesX86),
    ];
    if known_paths
        .into_iter()
        .flatten()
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
        .filter(|g| !g.name.trim().is_empty())
        .cloned()
        .collect();
    all.sort_by_key(|g| source_priority(&g.source));

    let mut deduped = Vec::new();
    let mut seen_unique_ids: HashSet<String> = HashSet::new();
    let mut seen_exe_paths: HashMap<String, DetectedGame> = HashMap::new();
    let mut seen_install_dirs: HashMap<String, DetectedGame> = HashMap::new();
    let mut seen_names: HashMap<String, DetectedGame> = HashMap::new();
    let mut diagnostics = Vec::new();

    for game in all {
        if game.name.trim().is_empty() {
            continue;
        }
        if !game.unique_id.is_empty() && !seen_unique_ids.insert(game.unique_id.to_lowercase()) {
            continue;
        }

        let mut dominated = false;

        if !game.exe_path.trim().is_empty() {
            let norm_exe = game.exe_path.trim().to_lowercase();
            if let Entry::Vacant(slot) = seen_exe_paths.entry(norm_exe) {
                slot.insert(game.clone());
            } else {
                dominated = true;
            }
        }

        if !dominated && !game.install_dir.trim().is_empty() {
            let norm_dir = game
                .install_dir
                .trim_end_matches(['\\', '/'])
                .to_lowercase();
            if !is_common_folder(&norm_dir) {
                if let Some(existing) = seen_install_dirs.get(&norm_dir) {
                    if NameNormalizer::are_same_game(&game.name, &existing.name)
                        || game.source.eq_ignore_ascii_case("Registry")
                        || game.source.eq_ignore_ascii_case("FolderScan")
                    {
                        dominated = true;
                    }
                } else {
                    seen_install_dirs.insert(norm_dir, game.clone());
                }
            }
        }

        if !dominated {
            let norm_name = NameNormalizer::normalize(&game.name);
            if !norm_name.is_empty() {
                if let Some(existing) = seen_names.get(&norm_name) {
                    let g_id = game.steam_app_id.parse::<i64>().unwrap_or(0);
                    let e_id = existing.steam_app_id.parse::<i64>().unwrap_or(0);
                    let has_distinct_steam_id = !game.steam_app_id.is_empty()
                        && !existing.steam_app_id.is_empty()
                        && game.steam_app_id != existing.steam_app_id
                        && g_id > 0
                        && e_id > 0;

                    let distinct_official = is_official_store(&game.source)
                        && is_official_store(&existing.source)
                        && !game.source.eq_ignore_ascii_case(&existing.source)
                        && !game.install_dir.eq_ignore_ascii_case(&existing.install_dir)
                        && !game
                            .launch_target
                            .eq_ignore_ascii_case(&existing.launch_target);

                    if has_distinct_steam_id || distinct_official {
                        diagnostics.push(format!(
                            "possible duplicate: '{}' ({}, {}) and '{}' ({}, {}) share the normalized title but are kept as distinct entries (no merge)",
                            game.name, game.source, game.unique_id, existing.name, existing.source, existing.unique_id
                        ));
                    } else {
                        dominated = true;
                        diagnostics.push(format!(
                            "possible duplicate: '{}' ({}, {}) resolved to the same identity as '{}' ({}, {}); kept '{}' only",
                            game.name, game.source, game.unique_id, existing.name, existing.source, existing.unique_id, existing.name
                        ));
                    }
                } else {
                    seen_names.insert(norm_name, game.clone());
                }
            }
        }

        if !dominated {
            deduped.push(game);
        }
    }

    (deduped, diagnostics)
}

#[cfg(test)]
mod tests {
    use super::{is_common_folder, merge_and_dedup, merge_and_dedup_with_diagnostics};
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents};

    #[test]
    fn common_folder_rules_match_csharp_known_paths_and_suffixes() {
        let desktop = super::known_folder(&FOLDERID_Desktop).unwrap();
        let documents = super::known_folder(&FOLDERID_Documents).unwrap();
        assert!(is_common_folder(&desktop));
        assert!(is_common_folder(&documents));
        assert!(is_common_folder(r"c:\games"));
        assert!(is_common_folder(r"d:\steamapps\common"));
        assert!(!is_common_folder(r"c:\users\other\desktop"));
        assert!(!is_common_folder(r"c:\custom\program files"));
    }

    #[derive(serde::Deserialize)]
    struct DedupFixture {
        cases: Vec<DedupCase>,
    }
    #[derive(serde::Deserialize)]
    struct DedupCase {
        groups: Vec<Vec<radial_core::models::DetectedGame>>,
        #[serde(rename = "expectedUniqueIds")]
        expected_unique_ids: Vec<String>,
    }

    #[test]
    fn dedup_fixtures_match_csharp_source_priority_results() {
        let fixture: DedupFixture =
            serde_json::from_str(include_str!("../../../tests/fixtures/dedup.json")).unwrap();
        for case in fixture.cases {
            let actual = super::merge_and_dedup(&case.groups)
                .into_iter()
                .map(|game| game.unique_id)
                .collect::<Vec<_>>();
            assert_eq!(actual, case.expected_unique_ids);
        }
    }

    #[test]
    fn dedup_uses_unicode_case_folding_for_executable_paths() {
        use radial_core::models::DetectedGame;

        let first = DetectedGame {
            name: "First Title".into(),
            source: "Manual".into(),
            launch_target: String::new(),
            launch_args: String::new(),
            install_dir: String::new(),
            exe_path: r"C:\Games\Ärea\Game.exe".into(),
            steam_app_id: String::new(),
            unique_id: "manual-first".into(),
            raw_name: None,
        };
        let second = DetectedGame {
            name: "Second Title".into(),
            source: "Manual".into(),
            launch_target: String::new(),
            launch_args: String::new(),
            install_dir: String::new(),
            exe_path: r"c:\games\ärea\game.EXE".into(),
            steam_app_id: String::new(),
            unique_id: "manual-second".into(),
            raw_name: None,
        };

        assert_eq!(merge_and_dedup(&[vec![first, second]]).len(), 1);
    }

    #[test]
    fn dedup_returns_duplicate_diagnostics_for_review() {
        use radial_core::models::DetectedGame;

        let make_game =
            |name: &str, source: &str, install_dir: &str, launch_target: &str, unique_id: &str| {
                DetectedGame {
                    name: name.into(),
                    source: source.into(),
                    launch_target: launch_target.into(),
                    launch_args: String::new(),
                    install_dir: install_dir.into(),
                    exe_path: String::new(),
                    steam_app_id: String::new(),
                    unique_id: unique_id.into(),
                    raw_name: None,
                }
            };
        let steam = make_game(
            "Example Game",
            "Steam",
            r"C:\Steam\Example",
            "steam://rungameid/101",
            "Steam_101",
        );
        let gog = make_game(
            "Example Game",
            "GOG",
            r"D:\GOG\Example",
            "goggalaxy://game/202",
            "GOG_202",
        );
        let (games, diagnostics) = merge_and_dedup_with_diagnostics(&[vec![steam, gog]]);

        assert_eq!(games.len(), 2);
        assert_eq!(diagnostics.len(), 1);
        assert!(diagnostics[0].contains("kept as distinct entries"));
    }
}
