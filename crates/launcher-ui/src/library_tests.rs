use super::library_history::update_group_launch_log;
use super::library_wheel::{group_item_value, load_group_file};
use super::*;

#[test]
fn custom_radial_json_maps_fields_and_relative_paths() {
    let root = std::env::temp_dir().join(format!(
        "radiallauncher-custom-wheel-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("radial.json");
    std::fs::write(
        &file,
        r#"{
                "group":"Action & Combat",
                "center":"back",
                "items":[{
                    "label":"Sample Game",
                    "path":"bin\\sample.exe",
                    "args":"-windowed",
                    "workingDir":"bin",
                    "steamAppId":"1234",
                    "uniqueId":"Manual_Sample",
                    "date":"2020"
                }]
            }"#,
    )
    .unwrap();

    let wheel = load_group_file(&file).unwrap();
    let item = &wheel["items"][0];
    assert_eq!(wheel["name"], "Action & Combat");
    assert_eq!(wheel["center"], "back");
    assert_eq!(item["Name"], "Sample Game");
    assert_eq!(
        item["LaunchTarget"],
        root.join("bin")
            .join("sample.exe")
            .to_string_lossy()
            .as_ref()
    );
    assert_eq!(item["LaunchArgs"], "-windowed");
    assert_eq!(
        item["InstallDir"],
        root.join("bin").to_string_lossy().as_ref()
    );
    assert_eq!(item["SteamAppId"], "1234");
    assert_eq!(item["UniqueId"], "Manual_Sample");
    assert_eq!(item["Date"], "2020");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn radial_wheel_reference_without_path_is_retained_for_subwheel_navigation() {
    let item = serde_json::json!({ "label": "Action", "wheel": "Action & Combat" });
    let mapped = group_item_value(&item, Path::new("C:\\Game Groups\\Games")).unwrap();
    assert_eq!(mapped["Name"], "Action");
    assert_eq!(mapped["Wheel"], "Action & Combat");
    assert_eq!(mapped["LaunchTarget"], "");
}

#[test]
fn franchise_children_keep_fields_and_resolve_relative_launch_paths() {
    let base = Path::new(r"C:\Game Groups\Action");
    let parent = serde_json::json!({
        "label": "Series Root",
        "path": "root.exe",
        "franchise": [{
            "label": "Series Entry",
            "path": "entries\\entry.exe",
            "args": "-safe",
            "workingDir": "entries",
            "icon": "entries\\cover.jpg",
            "date": "2020"
        }]
    });
    let mapped = group_item_value(&parent, base).unwrap();
    let child = &mapped["Franchise"][0];
    assert_eq!(child["Label"], "Series Entry");
    assert_eq!(
        child["LaunchTarget"],
        r"C:\Game Groups\Action\entries\entry.exe"
    );
    assert_eq!(child["LaunchArgs"], "-safe");
    assert_eq!(child["InstallDir"], r"C:\Game Groups\Action\entries");
    assert_eq!(
        child["IconPath"],
        r"C:\Game Groups\Action\entries\cover.jpg"
    );
    assert_eq!(child["Date"], "2020");
}

fn visible_test_game(name: &str, unique_id: &str, steam_app_id: &str) -> DetectedGame {
    DetectedGame {
        name: name.to_owned(),
        source: "Steam".to_owned(),
        launch_target: String::new(),
        launch_args: String::new(),
        install_dir: String::new(),
        exe_path: String::new(),
        steam_app_id: steam_app_id.to_owned(),
        unique_id: unique_id.to_owned(),
        raw_name: None,
    }
}

#[test]
fn legacy_identity_gate_entries_never_hide_discovered_games() {
    // Realistic legacy cache: two games previously judged
    // "not a game" by the old identity gate, plus live provider
    // failures that must survive the migration untouched.
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-gate-migration-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cache_failures.json");
    // Relative timestamps: save() prunes by real-clock TTLs, so
    // fixed historical dates would make preserved entries vanish.
    let now = radial_media::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| radial_media::time::format_iso_utc_ms(now - ago_ms);
    let legacy = serde_json::json!({
        "schema": 2,
        "entries": {
            "steam_570|gameidentitygate": {"kind": "NotAGame", "at": iso(11 * 86_400_000)},
            "reg_valorant|gameidentitygate": {"kind": "NotAGame", "at": iso(7 * 86_400_000)},
            "steam_570|steam": {"kind": "NotFound", "at": iso(3_600_000)},
            "reg_valorant|igdb": {"kind": "Network", "at": iso(3_600_000)}
        }
    });
    std::fs::write(&path, serde_json::to_string_pretty(&legacy).unwrap()).unwrap();

    let removed = migrate_legacy_identity_gate(&path);
    assert_eq!(removed, 2);

    // Both previously gated games are visible after migration.
    let hidden: Vec<String> = vec!["user_hidden_one".to_owned()];
    assert!(game_visible(
        &visible_test_game("Dota 2", "Steam_570", "570"),
        &hidden
    ));
    assert!(game_visible(
        &visible_test_game("VALORANT", "Reg_valorant", ""),
        &hidden
    ));
    // Manual entries are unaffected by migration and visibility.
    assert!(game_visible(
        &visible_test_game("My Game", "manual_1", ""),
        &hidden
    ));
    // Explicit user hide still wins.
    assert!(!game_visible(
        &visible_test_game("Hidden", "user_hidden_one", ""),
        &hidden
    ));
    // Spacewar/480 system filtering still applies.
    assert!(!game_visible(
        &visible_test_game("Spacewar", "steam_480", "480"),
        &hidden
    ));
    assert!(!game_visible(
        &visible_test_game("Spacewar", "steam_x", "0480"),
        &hidden
    ));
    // The launcher's own binaries/shortcut must never surface as a game.
    let mut own_shortcut = visible_test_game("Radial Launcher", "lnk_radial", "");
    own_shortcut.exe_path = r"C:\Program Files\RadialGuard\launcher-ui.exe".to_owned();
    own_shortcut.launch_target = own_shortcut.exe_path.clone();
    assert!(!game_visible(&own_shortcut, &hidden));
    let mut own_stage = visible_test_game("Radial Launcher", "manual_stage", "");
    own_stage.exe_path = r"C:\Games\dist\stage\launcher-ui.exe".to_owned();
    assert!(!game_visible(&own_stage, &hidden));
    let mut own_agent = visible_test_game("RadialGuard Agent", "reg_agent", "");
    own_agent.install_dir = r"C:\Program Files\RadialGuard".to_owned();
    assert!(!game_visible(&own_agent, &hidden));
    assert!(!game_visible(
        &visible_test_game("RadialLauncher", "lnk_other", ""),
        &hidden
    ));

    // Unrelated provider failures survive the migration on disk.
    let reloaded = radial_media::failure_cache::MediaFailureCache::load(&path);
    assert_eq!(reloaded.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn group_launch_log_preserves_and_increments_the_schema() {
    let mut log = serde_json::json!({
        "counts": { "game one": 2 },
        "months": { "2026-12": 4 },
        "other": "preserved"
    });
    update_group_launch_log(&mut log, "Game One", "2026-12");
    update_group_launch_log(&mut log, "Game Two", "2026-12");
    assert_eq!(log["counts"]["game one"], 3.0);
    assert_eq!(log["counts"]["game two"], 1.0);
    assert_eq!(log["months"]["2026-12"], 6.0);
    assert_eq!(log["other"], "preserved");
}
