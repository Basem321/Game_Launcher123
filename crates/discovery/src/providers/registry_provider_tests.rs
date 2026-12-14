use super::{in_package_cache, is_excluded_name, is_system_component};

#[test]
fn system_components_are_skipped_only_for_dword_one() {
    assert!(is_system_component(Some(1)));
    assert!(!is_system_component(Some(0)));
    assert!(!is_system_component(None));
}

#[test]
fn registry_exclusions_match_name_rules() {
    assert!(is_excluded_name("Example Vanguard Service"));
    assert!(is_excluded_name("Example Git Runtime"));
    assert!(!is_excluded_name("Example Edition"));
    // BUG-072: "Digital" contains "git" but is not Git.
    assert!(!is_excluded_name("Digital Deluxe Edition"));
}

#[test]
fn service_names_and_package_cache_paths_are_not_games() {
    // User-reported: "GameSDK Service" (Package Cache payload) showed
    // up as a launchable game.
    assert!(is_excluded_name("GameSDK Service"));
    assert!(is_excluded_name("Gaming Services"));
    assert!(is_excluded_name("Example Service"));
    assert!(!is_excluded_name("Serviceborne"));
    assert!(!is_excluded_name("TLauncher"));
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
fn publisher_short_tokens_match_whole_words_only() {
    assert!(!super::publisher_matches("Electronic Arts", "EA"));
    assert!(super::publisher_matches("EA Games", "EA"));
    assert!(!super::publisher_matches("Team17", "EA"));
    assert!(super::publisher_matches(
        "Electronic Arts",
        "Electronic Arts"
    ));
    assert!(!super::publisher_matches("Team17 Digital", "EA"));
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
