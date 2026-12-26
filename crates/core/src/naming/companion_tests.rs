use super::*;

fn entry(id: &str, name: &str, app: &str, install: &str, exe: &str) -> CompanionEntry {
    CompanionEntry {
        unique_id: id.to_owned(),
        name: name.to_owned(),
        steam_app_id: app.to_owned(),
        install_dir: install.to_owned(),
        exe_path: exe.to_owned(),
        launch_target: exe.to_owned(),
    }
}

#[test]
fn yharnam_companion_matches_bloodborne_full_title_and_keyword() {
    let lib = vec![
        entry(
            "FS_bloodborne",
            "Bloodborne",
            "",
            r"C:\Users\g\Bloodborne",
            r"C:\Users\g\Bloodborne\bbport\Bloodborne.exe",
        ),
        entry(
            "FS_elden",
            "ELDEN RING",
            "",
            r"C:\Users\g\ELDEN RING",
            r"C:\Users\g\ELDEN RING\Game\eldenring.exe",
        ),
        entry(
            "FS_nightreign",
            "ELDEN RING NIGHTREIGN",
            "",
            r"C:\Users\g\ELDEN RING NIGHTREIGN",
            r"C:\Users\g\ELDEN RING NIGHTREIGN\Game\nightreign.exe",
        ),
    ];
    let yh = entry(
        "Reg_yharnam",
        "Yharnam Together: Bloodborne Seamless Co-op",
        "",
        r"C:\Games\Yharnam Together",
        r"C:\Games\Yharnam Together\BLauncher.exe",
    );
    let found = classify_companion_in_library(&yh, &lib).expect("companion link");
    assert_eq!(found.base_unique_id, "FS_bloodborne");
    assert_eq!(found.base_name, "Bloodborne");
    assert_eq!(found.reason, "title");
    // Bloodborne itself is not a companion, and ELDEN RING NIGHTREIGN is not one either.
    assert!(classify_companion_in_library(&lib[0], &lib).is_none());
    assert!(classify_companion_in_library(&lib[2], &lib).is_none());
}

#[test]
fn each_required_false_positive_is_never_classified() {
    let lib = vec![
        entry(
            "l4d1",
            "Left 4 Dead",
            "500",
            r"C:\Steam\Left 4 Dead",
            r"C:\Steam\Left 4 Dead\left4dead.exe",
        ),
        entry(
            "portal",
            "Portal",
            "400",
            r"C:\Steam\Portal",
            r"C:\Steam\Portal\portal.exe",
        ),
        entry(
            "gta",
            "Grand Theft Auto",
            "271590",
            r"C:\Steam\GTA",
            r"C:\Steam\GTA\gta.exe",
        ),
        entry(
            "blood",
            "Bloodborne",
            "",
            r"C:\Games\Bloodborne",
            r"C:\Games\Bloodborne\bb.exe",
        ),
    ];
    for (id, name, app) in [
        ("c1", "Left 4 Dead 2", "550"),
        ("c2", "Left 4 Dead 2", ""),
        ("c3", "Portal Stories: Mel", ""),
        ("c4", "Grand Theft Auto Online", ""),
        ("c5", "ELDEN RING NIGHTREIGN", ""),
        ("c6", "TLauncher", ""),
        ("c7", "Bloodborne", ""),
    ] {
        let c = entry(id, name, app, r"D:\Other", &format!(r"D:\Other\{id}.exe"));
        assert!(
            classify_companion_in_library(&c, &lib).is_none(),
            "{name} must stay normal"
        );
    }
}

#[test]
fn store_entry_with_own_app_id_stays_normal_even_with_companion_title() {
    let lib = vec![entry(
        "blood",
        "Bloodborne",
        "",
        r"C:\Games\Bloodborne",
        r"C:\Games\Bloodborne\bb.exe",
    )];
    let steam_companion = entry(
        "Steam_99",
        "Bloodborne Seamless Co-op",
        "99999",
        r"C:\Steam\Mod",
        r"C:\Steam\Mod\launcher.exe",
    );
    assert!(classify_companion_in_library(&steam_companion, &lib).is_none());
}

#[test]
fn exe_inside_base_folder_not_main_exe_classifies() {
    let lib = vec![entry(
        "base",
        "Some Game",
        "123",
        r"C:\Games\Some Game",
        r"C:\Games\Some Game\SomeGame.exe",
    )];
    let launcher = entry(
        "reg1",
        "Some Mod Hub",
        "",
        r"C:\Games\Some Game\mod",
        r"C:\Games\Some Game\mod\Hub.exe",
    );
    let found = classify_companion_in_library(&launcher, &lib).expect("folder containment");
    assert_eq!(found.reason, "install-folder");
    // Base's own main exe is never classified against itself.
    let alias = entry(
        "reg2",
        "Duplicate Alias",
        "",
        r"C:\Games\Some Game",
        r"C:\Games\Some Game\SomeGame.exe",
    );
    assert!(classify_companion_in_library(&alias, &lib).is_none());
}

#[test]
fn shallow_shared_root_folder_is_not_enough_for_folder_rule() {
    let base = entry("base", "Base", "", r"C:\Games", r"C:\Games\A\a.exe");
    let other = entry("other", "Other", "", r"C:\Games\B", r"C:\Games\B\b.exe");
    assert!(!target_inside_base_folder_with(&other, &base, &[]));
}

#[test]
fn demo_suffix_and_strict_full_title_equality() {
    assert_eq!(
        demo_base_candidate_title("Fart Together Demo").as_deref(),
        Some("Fart Together")
    );
    assert_eq!(
        demo_base_candidate_title("Foo: Playtest").as_deref(),
        Some("Foo")
    );
    assert_eq!(
        demo_base_candidate_title("Foo (Beta)").as_deref(),
        Some("Foo")
    );
    assert_eq!(demo_base_candidate_title("Demo"), None);
    assert_eq!(demo_base_candidate_title("Demolition"), None);
    assert!(strict_title_equal("Fart Together", "fart  together"));
    assert!(!strict_title_equal("Fart", "Fart Together"));
    assert!(!strict_title_equal("Fart Together", "Fart Together 2"));
    assert!(!strict_title_equal("Portal Stories: Mel", "Portal"));
}

#[test]
fn online_candidates_extract_base_segment_for_companion() {
    let candidates = online_base_candidates("Yharnam Together: Bloodborne Seamless Co-op");
    assert!(
        candidates
            .iter()
            .any(|c| strict_title_equal(c, "Bloodborne")),
        "{candidates:?}"
    );
    assert_eq!(
        online_base_candidates("Fart Together Demo"),
        vec!["Fart Together"]
    );
    assert!(online_base_candidates("TLauncher").is_empty());
}
