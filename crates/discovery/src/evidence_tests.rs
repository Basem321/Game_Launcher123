use super::{inspect_install, paths_have_game_evidence};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_root(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!(
            "evidence-{name}-{}-{}",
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

#[test]
fn rejects_electron_desktop_app_bundle() {
    let root = temp_root("electron-app");
    write(&root, "WorkApp.exe", b"exe");
    write(&root, "resources.pak", &[0u8; 2048]);
    write(&root, "icudtl.dat", &[0u8; 2048]);
    write(&root, "v8_context_snapshot.bin", &[0u8; 2048]);
    write(&root, "chrome_100_percent.pak", &[0u8; 2048]);
    write(&root, "locales/en-US.pak", &[0u8; 2048]);
    write(&root, "ffmpeg.dll", b"dll");
    write(&root, "versions/5.12.5/WorkApp-app.exe", b"exe");
    write(&root, "versions/5.12.5/resources.pak", &[0u8; 2048]);
    write(
        &root,
        "versions/5.12.5/chrome_200_percent.pak",
        &[0u8; 2048],
    );
    write(&root, "versions/5.12.5/locales/ar.pak", &[0u8; 2048]);
    write(&root, "versions/5.12.5/d3dcompiler_47.dll", b"dll");
    write(&root, "Uninstall WorkApp.exe", b"exe");
    write(&root, "WorkAppUpdateService.exe", b"exe");

    assert!(!inspect_install(&root).is_game());
    assert!(!paths_have_game_evidence(&root, &root.join("WorkApp.exe")));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn detects_unity_and_unreal_installs() {
    let unity = temp_root("unity");
    write(&unity, "Game.exe", b"exe");
    write(&unity, "UnityPlayer.dll", b"dll");
    write(&unity, "Game_Data/globalgamemanagers", b"data");
    write(&unity, "Game_Data/Managed/Assembly-CSharp.dll", b"dll");
    let unity_evidence = inspect_install(&unity);
    assert!(unity_evidence.is_game());
    assert!(unity_evidence.engine);
    assert!(!unity_evidence.strong);

    let unreal = temp_root("unreal");
    write(
        &unreal,
        "Engine/Binaries/Win64/Game-Win64-Shipping.exe",
        b"exe",
    );
    write(&unreal, "Content/Paks/pakchunk0-Windows.pak", &[0u8; 2048]);
    write(&unreal, "Manifest_UFSFiles_Win64.txt", b"manifest");
    let unreal_evidence = inspect_install(&unreal);
    assert!(unreal_evidence.is_game());
    assert!(unreal_evidence.strong);
    fs::remove_dir_all(unity).unwrap();
    fs::remove_dir_all(unreal).unwrap();
}

#[test]
fn detects_store_sdks_and_graphics_runtimes() {
    let cases: &[(&str, &[&str])] = &[
        ("steam", &["steam_api64.dll"]),
        ("eos", &["EOSSDK-Win64-Shipping.dll"]),
        ("gog", &["goggame-123456.info"]),
        ("reshade", &["bin/ReShade64.dll"]),
        ("dlss", &["bin/nvngx_dlss.dll"]),
        ("anticheat", &["EasyAntiCheat/EasyAntiCheat.exe"]),
    ];
    for (name, files) in cases {
        let root = temp_root(name);
        write(&root, "game.exe", b"exe");
        for file in *files {
            write(&root, file, b"marker");
        }
        let evidence = inspect_install(&root);
        assert!(
            evidence.is_game(),
            "{name} should be game evidence: {evidence:?}"
        );
        assert!(evidence.strong, "{name} should be strong evidence");
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn detects_game_data_archives_and_console_payloads() {
    let data_pair = temp_root("bdt-pair");
    write(&data_pair, "game/data0.tpfbdt", &[0u8; 2048]);
    write(&data_pair, "game/data0.tpfbhd", &[0u8; 2048]);
    assert!(inspect_install(&data_pair).is_game());

    let console = temp_root("console-elf");
    write(&console, "out/eboot.elf", &vec![0u8; 1_000_000]);
    assert!(inspect_install(&console).is_game());

    let gameinfo = temp_root("source");
    write(&gameinfo, "game/cfg/gameinfo.txt", b"gameinfo");
    assert!(inspect_install(&gameinfo).is_game());

    let gamemaker = temp_root("gamemaker");
    write(&gamemaker, "data.win", &[0u8; 2048]);
    assert!(inspect_install(&gamemaker).is_game());

    let godot = temp_root("godot");
    write(&godot, "game.pck", &[0u8; 2048]);
    assert!(inspect_install(&godot).is_game());

    let renpy = temp_root("renpy");
    fs::create_dir_all(renpy.join("renpy")).unwrap();
    assert!(inspect_install(&renpy).is_game());

    for root in [data_pair, console, gameinfo, gamemaker, godot, renpy] {
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn detects_minecraft_runtime_layout() {
    let root = temp_root("minecraft");
    write(&root, "launcher_profiles.json", b"{}");
    fs::create_dir_all(root.join("versions")).unwrap();
    fs::create_dir_all(root.join("libraries")).unwrap();
    assert!(inspect_install(&root).is_game());

    let profiles_only = temp_root("profiles-only");
    write(&profiles_only, "launcher_profiles.json", b"{}");
    assert!(!inspect_install(&profiles_only).is_game());
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(profiles_only).unwrap();
}

#[test]
fn generic_paks_and_plain_apps_are_not_games() {
    let root = temp_root("plain-app");
    write(&root, "App.exe", b"exe");
    write(&root, "app.pak", &[0u8; 2048]);
    write(&root, "locales/en.pak", &[0u8; 2048]);
    write(&root, "Newtonsoft.Json.dll", b"dll");
    write(&root, "RepairApp.exe", b"exe");
    write(&root, "UpdateService.exe", b"exe");
    write(&root, "README.txt", b"notes");
    assert!(!inspect_install(&root).is_game());

    let empty = temp_root("empty");
    assert!(!inspect_install(&empty).is_game());
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(empty).unwrap();
}

#[test]
fn rejects_launcher_bundle_with_overlay_engine_and_chromium_paks() {
    let root = temp_root("launcher-overlay");
    write(&root, "Launcher.exe", b"exe");
    write(
        &root,
        "Extras/Overlay/EOSOverlayRenderer-Win64-Shipping.exe",
        b"exe",
    );
    write(&root, "Extras/Overlay/EOSOVH-Win64-Shipping.dll", b"dll");
    write(
        &root,
        "Extras/Overlay/Win64/chrome_100_percent.pak",
        &[0u8; 2048],
    );
    write(&root, "Extras/Overlay/Win64/resources.pak", &[0u8; 2048]);
    write(
        &root,
        "Extras/Overlay/Engine/Binaries/Win32/CrashReportClient.exe",
        b"exe",
    );
    assert!(!inspect_install(&root).is_game());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn paths_check_install_dir_or_executable_parent() {
    let root = temp_root("paths");
    write(&root, "Game/UnityPlayer.dll", b"dll");
    write(&root, "Game/Game.exe", b"exe");
    assert!(paths_have_game_evidence(
        Path::new(""),
        &root.join("Game/Game.exe")
    ));
    write(&root, "Plain/plain.exe", b"exe");
    assert!(!paths_have_game_evidence(
        Path::new(""),
        &root.join("Plain/plain.exe")
    ));
    fs::remove_dir_all(root).unwrap();
}
