use super::support::is_game_container;
use super::FolderScanProvider;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{SystemTime, UNIX_EPOCH},
};

fn scratch(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!(
            "radial-folder-scan-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&root).unwrap();
    root
}

fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

fn scan(desktop: &Path) -> Vec<radial_core::models::DetectedGame> {
    let mut games = Vec::new();
    FolderScanProvider.scan_desktop_directories(
        desktop,
        &mut games,
        &mut Vec::new(),
        &AtomicBool::new(false),
    );
    games
}

#[test]
fn desktop_game_container_scans_children_instead_of_the_container() {
    let root = scratch("container");
    write(&root, "Games/ExampleTitle/Program.exe", b"exe");
    write(&root, "Games/ExampleTitle/UnityPlayer.dll", b"dll");

    let games = scan(&root);
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].raw_name.as_deref(), Some("ExampleTitle"));
    assert!(PathBuf::from(&games[0].install_dir).ends_with("ExampleTitle"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn desktop_personal_folders_with_unrelated_exes_are_not_games() {
    let root = scratch("personal");
    write(&root, "basem's files/IDMSetup.exe", b"exe");
    write(&root, "basem's files/notes.txt", b"notes");
    write(&root, "Downloads/Internet Download Manager.exe", b"exe");
    write(&root, "Downloads/readme.txt", b"notes");

    assert!(scan(&root).is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn desktop_direct_folder_requires_game_evidence_not_name_resemblance() {
    let root = scratch("direct");
    write(&root, "Personal/random.exe", b"exe");
    write(&root, "My Cool Game/random.exe", b"exe");
    write(&root, "My Cool Game/steam_api64.dll", b"dll");

    let games = scan(&root);
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].raw_name.as_deref(), Some("My Cool Game"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn game_container_names_are_structural() {
    assert!(is_game_container("Games"));
    assert!(is_game_container("My Games"));
    assert!(!is_game_container("Epic Games"));
    assert!(!is_game_container("Riot Games"));
}

#[test]
fn bonus_unity_app_does_not_beat_main_game_executable() {
    let root = scratch("bonus");
    write(&root, "Games/Title/Game/main.exe", b"exe");
    write(&root, "Games/Title/Game/data0.bdt", &[0u8; 2048]);
    write(&root, "Games/Title/Game/data0.bhd", &[0u8; 2048]);
    write(&root, "Games/Title/Game/steam_api64.dll", b"dll");
    write(&root, "Games/Title/Artbook/Art.exe", b"exe");
    write(&root, "Games/Title/Artbook/UnityPlayer.dll", b"dll");
    write(
        &root,
        "Games/Title/Artbook/Art_Data/globalgamemanagers",
        b"data",
    );

    let games = scan(&root);
    assert_eq!(games.len(), 1);
    let exe = games[0].exe_path.replace('/', "\\").to_ascii_lowercase();
    assert!(
        exe.ends_with("\\game\\main.exe"),
        "main game exe must win over bonus Unity app: {}",
        games[0].exe_path
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn electron_app_folder_is_not_a_game() {
    let root = scratch("electron");
    write(&root, "MyApp/MyApp.exe", b"exe");
    write(&root, "MyApp/resources.pak", &[0u8; 2048]);
    write(&root, "MyApp/icudtl.dat", &[0u8; 2048]);
    write(&root, "MyApp/locales/en-US.pak", &[0u8; 2048]);
    write(
        &root,
        "MyApp/versions/1.0/chrome_100_percent.pak",
        &[0u8; 2048],
    );

    assert!(scan(&root).is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn nested_custom_port_with_game_data_and_graphics_runtime_is_detected() {
    let root = scratch("port");
    write(&root, "Games/PortTitle/port/PortTitle.exe", b"exe");
    write(&root, "Games/PortTitle/port/game/data.tpfbdt", &[0u8; 2048]);
    write(&root, "Games/PortTitle/port/game/data.tpfbhd", &[0u8; 2048]);
    write(&root, "Games/PortTitle/port/bin/nvngx_dlss.dll", b"dll");

    let games = scan(&root);
    assert_eq!(games.len(), 1);
    let exe = games[0].exe_path.replace('/', "\\").to_ascii_lowercase();
    assert!(
        exe.ends_with("\\port\\porttitle.exe"),
        "{}",
        games[0].exe_path
    );
    fs::remove_dir_all(root).unwrap();
}
