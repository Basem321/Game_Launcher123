use super::support::{is_excluded_shortcut, is_game_container};
use super::FolderScanProvider;
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn desktop_game_container_scans_children_instead_of_the_container() {
    let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!(
            "radial-folder-scan-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let container = scratch.join("Games");
    let title = container.join("ExampleTitle");
    fs::create_dir_all(&title).unwrap();
    fs::write(title.join("Program.exe"), b"fixture").unwrap();

    let mut games = Vec::new();
    FolderScanProvider.scan_desktop_directories(&scratch, &mut games, &mut Vec::new());

    assert_eq!(games.len(), 1);
    assert_eq!(games[0].raw_name.as_deref(), Some("ExampleTitle"));
    assert!(PathBuf::from(&games[0].install_dir).ends_with("ExampleTitle"));
    fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn container_and_shortcut_filters_match_shared_csharp_data() {
    assert!(is_game_container("Games"));
    assert!(!is_game_container("Epic Games"));
    assert!(!is_game_container("Riot Games"));
    assert!(is_excluded_shortcut("Cursor"));
    assert!(is_excluded_shortcut("Visual Studio"));
}
