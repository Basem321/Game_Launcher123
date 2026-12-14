use super::*;

#[test]
fn protects_anticheat_voice_vpn_and_system() {
    let ctx = ProtectedContext::default();
    for name in [
        "vgc.exe",
        "EasyAntiCheat_EOS.exe",
        "BEService.exe",
        "Discord.exe",
        "DiscordPTB.exe",
        "wireguard.exe",
        "lsass.exe",
        "svchost.exe",
    ] {
        assert!(
            ProtectedList::is_protected_exe(name, None, None, &ctx),
            "{name} must be protected"
        );
    }
    assert!(!ProtectedList::is_protected_exe(
        "OneDrive.exe",
        None,
        None,
        &ctx
    ));
}

#[test]
fn anti_cheat_folder_marker_matches_suffixed_names() {
    let ctx = ProtectedContext::default();
    assert!(ProtectedList::is_protected_exe(
        "helper.exe",
        Some(r"C:\Program Files\EasyAntiCheat_EOS\helper.exe"),
        None,
        &ctx
    ));
    assert!(ProtectedList::is_protected_exe(
        "vgc.exe",
        Some(r"C:\Program Files\Riot Vanguard\vgc.exe"),
        None,
        &ctx
    ));
}

#[test]
fn protected_folder_prefix_requires_a_separator() {
    let ctx = ProtectedContext {
        protected_folders: vec![r"D:\Games\MyTitle".into()],
        ..Default::default()
    };
    assert!(ProtectedList::is_protected_exe(
        "data.bin",
        Some(r"D:\Games\MyTitle\data.bin"),
        None,
        &ctx
    ));
    assert!(!ProtectedList::is_protected_exe(
        "data.bin",
        Some(r"D:\Games\MyTitle2\data.bin"),
        None,
        &ctx
    ));
}

#[test]
fn protects_active_game_tree_and_folders() {
    let ctx = ProtectedContext {
        game_pid: Some(4120),
        game_exe: Some("mygame.exe".into()),
        game_tree_pids: vec![4120, 4199],
        protected_folders: vec![r"D:\Games\MyTitle".into()],
        user_protected: vec!["obs64.exe".into()],
    };
    assert!(ProtectedList::is_protected_exe(
        "helper.exe",
        None,
        Some(4199),
        &ctx
    ));
    assert!(ProtectedList::is_protected_exe(
        "updater.exe",
        Some(r"D:\Games\MyTitle\bin\updater.exe"),
        Some(9999),
        &ctx
    ));
    assert!(ProtectedList::is_protected_exe(
        "obs64.exe",
        None,
        None,
        &ctx
    ));
}

#[test]
fn service_with_active_dependents_is_protected() {
    assert!(ProtectedList::is_protected_service(
        "DoSvc",
        &["SomeDependent".into()]
    ));
    assert!(!ProtectedList::is_protected_service("DoSvc", &[]));
    assert!(ProtectedList::is_protected_service("vgc", &[]));
}

#[test]
fn normalize_path_resolves_dot_segments_and_prefixes() {
    assert_eq!(
        ProtectedList::normalize_path(r"C:\Games\..\Games\X.EXE"),
        "c:/games/x.exe"
    );
    assert_eq!(
        ProtectedList::normalize_path(r"\\?\C:\Games\.\X.EXE"),
        "c:/games/x.exe"
    );
    assert_eq!(
        ProtectedList::normalize_path(r"C:\Games\\Sub\\\X.EXE"),
        "c:/games/sub/x.exe"
    );
    assert_eq!(
        ProtectedList::normalize_path(r"C:\..\evil.exe"),
        "c:/evil.exe"
    );
}

#[test]
fn short_83_spelling_of_protected_stem_is_protected() {
    let ctx = ProtectedContext::default();
    assert!(ProtectedList::is_protected_exe(
        "SVCHOS~1.EXE",
        None,
        None,
        &ctx
    ));
    assert!(ProtectedList::is_protected_exe(
        "svchost.exe",
        None,
        None,
        &ctx
    ));
}
