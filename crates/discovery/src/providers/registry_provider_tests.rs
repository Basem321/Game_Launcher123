use super::{in_package_cache, is_system_component};
use crate::providers::common::registry_entry_is_stub;

#[test]
fn registry_display_name_stub_rejected_even_with_ico_icon() {
    // DisplayIcon is .ico so icon_is_stub is false and top_level_exe picks a wrapper.
    assert!(registry_entry_is_stub(
        "RED Launcher",
        r"C:\Games\CP\wrapper.exe"
    ));
    assert!(registry_entry_is_stub(
        "RED prelauncher",
        r"C:\Games\CP\game.exe"
    ));
    assert!(registry_entry_is_stub("red_prelauncher", ""));
    assert!(!registry_entry_is_stub(
        "Cyberpunk 2077",
        r"C:\Games\CP\game.exe"
    ));
    assert!(!registry_entry_is_stub(
        "TLauncher",
        r"C:\Games\TL\TLauncher.exe"
    ));
}

#[test]
fn system_components_are_skipped_only_for_dword_one() {
    assert!(is_system_component(Some(1)));
    assert!(!is_system_component(Some(0)));
    assert!(!is_system_component(None));
}

#[test]
fn package_cache_paths_are_not_games() {
    assert!(in_package_cache(
        r"C:\ProgramData\Package Cache\{a2676cbf-0000-0000-0000-000000000000}\GameSDK.exe"
    ));
    assert!(in_package_cache(
        "C:/ProgramData/Package Cache/{guid}/x.exe"
    ));
    assert!(!in_package_cache(
        r"C:\Games\Package Cache Simulator\game.exe"
    ));
    assert!(!in_package_cache(r"C:\Games\Elden Ring\eldenring.exe"));
}

#[test]
fn display_icon_parsing_respects_quotes_and_commas() {
    assert_eq!(
        super::parse_display_icon(r#""C:\A,B\game.exe",0"#),
        r"C:\A,B\game.exe"
    );
    assert_eq!(
        super::parse_display_icon(r"C:\Games\g.exe,0"),
        r"C:\Games\g.exe"
    );
}
