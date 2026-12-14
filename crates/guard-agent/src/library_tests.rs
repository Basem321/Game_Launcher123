use super::*;

#[test]
fn parses_library_json_v2_and_v1_and_ignores_uris() {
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
    assert!(games.is_discovered_exe(
        "CrashHandler64.exe",
        Some("C:/Games/Game One/CrashHandler64.exe")
    ));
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
    let games =
        r#"[{"Name":"Game","InstallDir":"C:\\Games\\Game","ExePath":"C:\\Games\\Game\\Game.exe"}]"#;
    assert!(
        KnownGames::from_library_json(&format!(r#"{{"schema":1,"games":{games}}}"#))
            .exe_names
            .is_empty()
    );
    assert!(
        KnownGames::from_library_json(&format!(r#"{{"games":{games}}}"#))
            .exe_names
            .is_empty()
    );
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
    // BUG-055: env mutation is process-global — serialize env-touching
    // tests and restore via guard even on panic paths we control.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _env_guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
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
