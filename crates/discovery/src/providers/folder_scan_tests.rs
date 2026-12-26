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

#[test]
fn own_launcher_binaries_and_folders_are_never_discovered() {
    let root = scratch("self-exclude");
    write(&root, "Games/Radial Launcher/launcher-ui.exe", b"exe");
    write(&root, "Games/Radial Launcher/steam_api64.dll", b"dll");
    write(&root, "Games/RadialGuard/guard-service.exe", b"exe");
    write(&root, "Games/RadialGuard/steam_api64.dll", b"dll");
    write(&root, "Games/Normal/Normal.exe", b"exe");
    write(&root, "Games/Normal/steam_api64.dll", b"dll");

    let games = scan(&root);
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].raw_name.as_deref(), Some("Normal"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn publisher_stub_skipped_in_favor_of_real_game_exe_and_tlauncher_kept() {
    let root = scratch("stubs");
    write(&root, "Games/Cyberpunk 2077/REDprelauncher.exe", b"exe");
    write(&root, "Games/Cyberpunk 2077/steam_api64.dll", b"dll");
    write(
        &root,
        "Games/Cyberpunk 2077/bin/x64/Cyberpunk2077.exe",
        b"exe",
    );
    write(&root, "Games/StubOnly/REDlauncher.exe", b"exe");
    write(&root, "Games/StubOnly/steam_api64.dll", b"dll");
    write(&root, "Games/TLauncher/TLauncher.exe", b"exe");
    write(&root, "Games/TLauncher/launcher_profiles.json", b"{}");
    fs::create_dir_all(root.join("Games/TLauncher/versions")).unwrap();

    let games = scan(&root);
    assert_eq!(games.len(), 2, "{games:?}");
    let cp = games
        .iter()
        .find(|g| g.name == "Cyberpunk 2077")
        .expect("real game exe found inside bin/x64");
    assert!(cp
        .exe_path
        .replace('/', "\\")
        .to_ascii_lowercase()
        .ends_with("\\bin\\x64\\cyberpunk2077.exe"));
    assert!(games.iter().any(|g| g.name == "TLauncher"));
    assert!(!games.iter().any(|g| g.name == "StubOnly"));
    fs::remove_dir_all(root).unwrap();
}

fn write_lnk(lnk_path: &Path, target: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let uninit = init.is_ok();
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        let target_w: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
        link.SetPath(PCWSTR(target_w.as_ptr())).unwrap();
        let persist: IPersistFile = link.cast().unwrap();
        let lnk_w: Vec<u16> = lnk_path.as_os_str().encode_wide().chain(Some(0)).collect();
        persist.Save(PCWSTR(lnk_w.as_ptr()), true).unwrap();
        if uninit {
            CoUninitialize();
        }
    }
}

#[test]
fn stub_and_self_shortcuts_resolve_parent_or_hide() {
    use super::support::scan_lnk;
    let root = scratch("stub-lnk");
    let game_dir = root.join("Cyberpunk");
    fs::create_dir_all(&game_dir).unwrap();
    for exe in ["Cyberpunk2077.exe", "RED prelauncher.exe", "wrapper.exe"] {
        fs::write(game_dir.join(exe), b"MZ fake executable payload").unwrap();
    }
    fs::write(game_dir.join("UnityPlayer.dll"), b"engine evidence").unwrap();

    let lnk_wrapper = root.join("RED Launcher.lnk");
    write_lnk(&lnk_wrapper, &game_dir.join("wrapper.exe"));
    let lnk_stub = root.join("RED prelauncher.lnk");
    write_lnk(&lnk_stub, &game_dir.join("RED prelauncher.exe"));

    let mut games = Vec::new();
    let mut seen = Vec::new();
    let cancel = AtomicBool::new(false);
    scan_lnk(&lnk_wrapper, &mut games, &mut seen, &cancel);
    scan_lnk(&lnk_stub, &mut games, &mut seen, &cancel);
    assert_eq!(
        games.len(),
        1,
        "both resolve to the same verified parent game"
    );
    assert_eq!(games[0].name, "Cyberpunk");
    assert!(
        games[0].unique_id.starts_with("FS_"),
        "stub substitution branch"
    );

    // Stub shortcut in a tree with no game evidence is hidden.
    let bare = root.join("BareStubFolder");
    fs::create_dir_all(&bare).unwrap();
    fs::write(bare.join("tool.exe"), b"MZ").unwrap();
    let bare_lnk = root.join("Red_prelauncher.lnk");
    write_lnk(&bare_lnk, &bare.join("tool.exe"));
    scan_lnk(&bare_lnk, &mut games, &mut seen, &cancel);
    assert_eq!(games.len(), 1, "no-evidence stub hidden");

    // Self launcher shortcut in a custom directory is excluded.
    let own_dir = root.join("CustomLauncherDir");
    fs::create_dir_all(&own_dir).unwrap();
    fs::write(own_dir.join("launcher-ui.exe"), b"MZ").unwrap();
    let own_lnk = root.join("Launcher Shortcut.lnk");
    write_lnk(&own_lnk, &own_dir.join("launcher-ui.exe"));
    scan_lnk(&own_lnk, &mut games, &mut seen, &cancel);
    assert_eq!(games.len(), 1, "own launcher .lnk excluded");

    let _ = fs::remove_dir_all(&root);
}
