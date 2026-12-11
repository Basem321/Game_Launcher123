use super::support::{exe_resembles_folder, is_excluded_shortcut, is_game_container};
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
    FolderScanProvider.scan_desktop_directories(
        &scratch,
        &mut games,
        &mut Vec::new(),
        &std::sync::atomic::AtomicBool::new(false),
    );

    assert_eq!(games.len(), 1);
    assert_eq!(games[0].raw_name.as_deref(), Some("ExampleTitle"));
    assert!(PathBuf::from(&games[0].install_dir).ends_with("ExampleTitle"));
    fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn desktop_personal_folder_with_unrelated_exe_is_not_a_game() {
    let resemblance = exe_resembles_folder("basem's files", std::path::Path::new("IDMSetup.exe"));
    assert!(!resemblance);
    assert!(!exe_resembles_folder(
        "Downloads",
        std::path::Path::new("Internet Download Manager.exe")
    ));
    assert!(exe_resembles_folder(
        "Elden Ring",
        std::path::Path::new("eldenring.exe")
    ));
    assert!(exe_resembles_folder(
        "CP2077",
        std::path::Path::new("Cyberpunk2077.exe")
    ));
    assert!(exe_resembles_folder(
        "Witcher 3",
        std::path::Path::new("witcher3.exe")
    ));
}

#[test]
fn desktop_direct_folder_needs_resembling_exe_but_container_children_do_not() {
    let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!(
            "radial-folder-scan-direct-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let personal = scratch.join("basem's files");
    fs::create_dir_all(&personal).unwrap();
    fs::write(personal.join("IDMSetup.exe"), b"fixture").unwrap();
    let game_folder = scratch.join("Elden Ring");
    fs::create_dir_all(&game_folder).unwrap();
    fs::write(game_folder.join("eldenring.exe"), b"fixture").unwrap();

    let mut games = Vec::new();
    FolderScanProvider.scan_desktop_directories(
        &scratch,
        &mut games,
        &mut Vec::new(),
        &std::sync::atomic::AtomicBool::new(false),
    );

    assert_eq!(games.len(), 1);
    assert_eq!(games[0].raw_name.as_deref(), Some("Elden Ring"));
    fs::remove_dir_all(scratch).unwrap();
}

#[test]
fn container_and_shortcut_filters_match_shared_data() {
    assert!(is_game_container("Games"));
    assert!(!is_game_container("Epic Games"));
    assert!(!is_game_container("Riot Games"));
    assert!(is_excluded_shortcut("Cursor"));
    assert!(is_excluded_shortcut("Visual Studio"));
}
