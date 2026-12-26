use super::{is_common_folder, merge_and_dedup, merge_and_dedup_with_diagnostics};
use radial_core::models::DetectedGame;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents};

#[test]
fn dominated_steam_duplicate_backfills_missing_steam_app_id() {
    let game = |name: &str, source: &str, exe: &str, app_id: &str, uid: &str| DetectedGame {
        name: name.into(),
        source: source.into(),
        launch_target: exe.into(),
        launch_args: String::new(),
        install_dir: r"D:\Games\CustomGame".into(),
        exe_path: exe.into(),
        steam_app_id: app_id.into(),
        unique_id: uid.into(),
        raw_name: None,
    };
    // Same unique_id: kept non-Steam holder lacks AppID, dominated Steam entry has it.
    let kept = game(
        "Custom Game",
        "Epic",
        r"D:\Games\CustomGame\game.exe",
        "",
        "UID_1",
    );
    let steam_same_uid = game(
        "Custom Game",
        "Steam",
        r"D:\Games\CustomGame\game.exe",
        "2475490",
        "UID_1",
    );
    let merged = merge_and_dedup(&[vec![kept], vec![steam_same_uid]]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].steam_app_id, "2475490");

    // Same exe path (different unique_id): FolderScan holder backfilled from Steam AppID.
    let holder = game(
        "Custom Game",
        "Epic",
        r"D:\Games\CustomGame\game.exe",
        "",
        "EPIC_1",
    );
    let steam_other_uid = game(
        "Custom Game",
        "Steam",
        r"D:\Games\CustomGame\game.exe",
        "2475490",
        "Steam_2475490",
    );
    // Force non-Steam holder to be processed first via equal-priority ordering check:
    let merged2 = merge_and_dedup(&[vec![holder], vec![steam_other_uid]]);
    assert_eq!(merged2.len(), 1);
    // Steam priority (0) sorts first, so Steam wins; AppID is still present.
    assert_eq!(merged2[0].steam_app_id, "2475490");
}

#[test]
fn common_folder_rules_match_known_paths_and_suffixes() {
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
fn dedup_fixtures_match_source_priority_results() {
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
        exe_path: "C:\\Games\\Ärea\\Game.exe".into(),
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
        exe_path: "c:\\games\\ärea\\game.EXE".into(),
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

fn game_named(
    name: &str,
    source: &str,
    install_dir: &str,
    launch_target: &str,
    exe_path: &str,
    unique_id: &str,
) -> DetectedGame {
    DetectedGame {
        name: name.into(),
        source: source.into(),
        launch_target: launch_target.into(),
        launch_args: String::new(),
        install_dir: install_dir.into(),
        exe_path: exe_path.into(),
        steam_app_id: String::new(),
        unique_id: unique_id.into(),
        raw_name: None,
    }
}

#[test]
fn dropped_game_leaves_no_ghost_markers() {
    // BUG-064: G2 is dropped by name, but its install dir must not
    // block a later legitimate game installed there.
    let g1 = game_named(
        "Shared Title",
        "Steam",
        r"C:\Steam\Shared",
        "steam://rungameid/1",
        r"C:\Steam\Shared\a.exe",
        "g1",
    );
    let g2 = game_named(
        "Shared Title",
        "Registry",
        r"D:\Other\Shared",
        r"D:\Other\Shared\b.exe",
        r"D:\Other\Shared\b.exe",
        "g2",
    );
    let g3 = game_named(
        "Different Title",
        "Registry",
        r"D:\Other\Shared",
        r"D:\Other\Shared\c.exe",
        r"D:\Other\Shared\c.exe",
        "g3",
    );
    let games = merge_and_dedup(&[vec![g1, g2, g3]]);
    assert!(
        games.iter().any(|g| g.unique_id == "g3"),
        "g3 must survive: dropped g2 left no ghost install-dir marker; got {:?}",
        games
            .iter()
            .map(|g| g.unique_id.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn third_duplicate_of_second_official_is_dropped() {
    // BUG-065: Epic copy of the GOG entry (same title, trailing
    // slash difference only) must be compared against GOG too.
    let steam = game_named(
        "Example Game",
        "Steam",
        r"C:\Steam\Example",
        "steam://rungameid/101",
        r"C:\Steam\Example\game.exe",
        "Steam_101",
    );
    let gog = game_named(
        "Example Game",
        "GOG",
        r"D:\GOG\Example",
        "goggalaxy://game/202",
        r"D:\GOG\Example\game.exe",
        "GOG_202",
    );
    let epic_dup = game_named(
        "Example Game",
        "Epic",
        r"D:\GOG\Example\\",
        "goggalaxy://game/202",
        r"E:\Elsewhere\game.exe",
        "Epic_999",
    );
    let games = merge_and_dedup(&[vec![steam, gog, epic_dup]]);
    assert_eq!(games.len(), 2, "third duplicate of GOG must be dropped");
}
