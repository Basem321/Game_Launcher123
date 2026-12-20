use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "radial-anticheat-{}-{}-{}",
        std::process::id(),
        label,
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn shipped_registry_contains_core_providers_and_warnings() {
    let registry = AntiCheatRegistry::shipped();
    for id in [
        "vanguard",
        "easy_anti_cheat",
        "battleye",
        "ea_anticheat",
        "ricochet",
    ] {
        let provider = registry.provider(id).expect("provider present");
        assert!(!provider.name.is_empty());
        assert!(!provider.processes.is_empty());
        assert!(
            provider.warning.contains("anti-cheat"),
            "warning must explain anti-cheat risk"
        );
    }
    assert!(AntiCheatRegistry::parse(r#"{"schema":2,"providers":[]}"#).is_err());
    assert!(AntiCheatRegistry::parse("not json").is_err());
    assert!(AntiCheatRegistry::shipped()
        .for_process("VGC.EXE")
        .iter()
        .any(|provider| provider.id == "vanguard"));
}

#[test]
fn synthetic_registry_matches_processes_paths_and_identifiers() {
    let raw = r#"{
      "schema": 1,
      "providers": [{
        "id": "test-ac",
        "name": "Test Anti-Cheat",
        "processes": ["test-ac-service", "test-ac.exe"],
        "folder_markers": ["test-ac-folder"],
        "executable_markers": ["guarded-game"],
        "warning": "test warning: anti-cheat consent required"
      }, {
        "id": "folder-ac",
        "name": "Folder Anti-Cheat",
        "processes": ["folder-svc"],
        "folder_markers": ["folder-ac-dir"],
        "executable_markers": [],
        "warning": "test warning"
      }]
    }"#;
    let registry = AntiCheatRegistry::parse(raw).unwrap();
    assert!(!registry.for_process("TEST-AC-SERVICE.exe").is_empty());
    assert!(registry.for_process("ordinary.exe").is_empty());
    assert!(registry
        .for_game_identifier("Guarded-Game.exe")
        .iter()
        .any(|provider| provider.id == "test-ac"));
    assert!(registry.for_game_identifier("unrelated.exe").is_empty());

    let dir = temp_dir("markers");
    let game_dir = dir.join("SomeGame").join("bin");
    fs::create_dir_all(&game_dir).unwrap();
    let exe = game_dir.join("guarded-game.exe");
    fs::write(&exe, b"fixture").unwrap();
    assert!(registry
        .for_game_path(&exe)
        .iter()
        .any(|provider| provider.id == "test-ac"));

    let folder_game = dir.join("OtherGame").join("folder-ac-dir").join("game.exe");
    fs::create_dir_all(folder_game.parent().unwrap()).unwrap();
    fs::write(&folder_game, b"fixture").unwrap();
    assert!(registry
        .for_game_path(&folder_game)
        .iter()
        .any(|provider| provider.id == "folder-ac"));

    let clean = dir.join("CleanGame").join("clean.exe");
    fs::create_dir_all(clean.parent().unwrap()).unwrap();
    fs::write(&clean, b"fixture").unwrap();
    assert!(registry.for_game_path(&clean).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shipped_registry_detects_game_paths_without_listing_real_games() {
    let dir = temp_dir("shipped");
    let eac = dir.join("EasyAntiCheat").join("start_protected_game.exe");
    fs::create_dir_all(eac.parent().unwrap()).unwrap();
    fs::write(&eac, b"fixture").unwrap();
    assert!(AntiCheatRegistry::shipped()
        .for_game_path(&eac)
        .iter()
        .any(|provider| provider.id == "easy_anti_cheat"));
    let be = dir.join("BattlEye").join("BEService.exe");
    fs::create_dir_all(be.parent().unwrap()).unwrap();
    fs::write(&be, b"fixture").unwrap();
    assert!(AntiCheatRegistry::shipped()
        .for_game_path(&be)
        .iter()
        .any(|provider| provider.id == "battleye"));
    assert!(AntiCheatRegistry::shipped()
        .for_game_path(Path::new(r"C:\Neutral\plain.exe"))
        .is_empty());
    let _ = fs::remove_dir_all(&dir);
}
