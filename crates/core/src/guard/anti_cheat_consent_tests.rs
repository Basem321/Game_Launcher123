use super::*;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "radial-consent-{}-{}-{}",
        std::process::id(),
        label,
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_consents(dir: &Path, value: serde_json::Value) {
    fs::write(dir.join(CONSENT_FILE), value.to_string()).unwrap();
}

#[test]
fn ordinary_games_are_never_refused_and_need_no_store() {
    let dir = temp_dir("ordinary");
    fs::write(dir.join(CONSENT_FILE), b"{corrupt").unwrap();
    assert!(consent_refusal_for_exe_in(&dir, r"C:\Games\Sync\sync.exe").is_ok());
    assert!(consent_refusal_for_exe_opt(None, "sync.exe").is_ok());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn detected_anti_cheat_is_refused_without_matching_explicit_consent() {
    let dir = temp_dir("refused");
    let exe = r"C:\Games\EasyAntiCheat\Game.exe";
    let missing = consent_refusal_for_exe_in(&dir, exe).unwrap_err();
    assert!(missing.contains("Easy Anti-Cheat"));
    assert!(missing.contains("No automatic opt-in"));
    assert!(consent_refusal_for_exe_opt(None, exe).is_err());

    write_consents(
        &dir,
        json!({
            "schema_version": 1,
            "game_consents": {
                "exe:other": {"exe_stem": "other", "providers": ["easy_anti_cheat"], "acknowledged": true}
            }
        }),
    );
    assert!(consent_refusal_for_exe_in(&dir, exe).is_err());

    write_consents(
        &dir,
        json!({
            "schema_version": 1,
            "game_consents": {
                "exe:game": {"exe_stem": "game", "providers": ["easy_anti_cheat"], "acknowledged": false}
            }
        }),
    );
    assert!(consent_refusal_for_exe_in(&dir, exe).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn acknowledged_consent_covering_every_detected_provider_allows_that_game() {
    let dir = temp_dir("allowed");
    let exe = r"C:\Games\EasyAntiCheat\Game.exe";
    write_consents(
        &dir,
        json!({
            "schema_version": 1,
            "peer": null,
            "game_consents": {
                "some-library-id": {
                    "exe_stem": "game",
                    "providers": ["easy_anti_cheat"],
                    "acknowledged": true
                }
            }
        }),
    );
    assert!(consent_refusal_for_exe_in(&dir, exe).is_ok());
    // Same stem with extra anti-cheat markers needs consent for both providers.
    write_consents(
        &dir,
        json!({
            "schema_version": 1,
            "game_consents": {
                "some-library-id": {
                    "exe_stem": "game",
                    "providers": ["easy_anti_cheat"],
                    "acknowledged": true
                }
            }
        }),
    );
    assert!(consent_refusal_for_exe_in(&dir, r"C:\EasyAntiCheat\BEService.exe").is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_oversized_or_unversioned_store_fails_closed_for_detected_games() {
    let dir = temp_dir("corrupt");
    let exe = r"C:\Games\EasyAntiCheat\Game.exe";
    fs::write(dir.join(CONSENT_FILE), b"{corrupt").unwrap();
    assert!(consent_refusal_for_exe_in(&dir, exe).is_err());

    write_consents(
        &dir,
        json!({"schema_version": 2, "game_consents": {
            "exe:game": {"exe_stem": "game", "providers": ["easy_anti_cheat"], "acknowledged": true}
        }}),
    );
    assert!(consent_refusal_for_exe_in(&dir, exe).is_err());

    write_consents(
        &dir,
        json!({"schema_version": 1, "game_consents": {
            "": {"exe_stem": "", "providers": ["easy_anti_cheat"], "acknowledged": true}
        }}),
    );
    assert!(consent_refusal_for_exe_in(&dir, exe).is_err());

    // Legacy `peer` objects from removed relay support are ignored, but a
    // valid consent still allows the game.
    write_consents(
        &dir,
        json!({
            "schema_version": 1,
            "peer": {"host": "", "port": 0, "public_key": "", "fingerprint": ""},
            "game_consents": {
                "exe:game": {"exe_stem": "game", "providers": ["easy_anti_cheat"], "acknowledged": true}
            }
        }),
    );
    assert!(consent_refusal_for_exe_in(&dir, exe).is_ok());

    fs::write(dir.join(CONSENT_FILE), vec![b'x'; 300 * 1024]).unwrap();
    assert!(consent_refusal_for_exe_in(&dir, exe).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn folder_marker_detection_uses_the_supplied_executable_path() {
    let dir = temp_dir("folder");
    let marker_dir = dir.join("BattlEye");
    fs::create_dir_all(&marker_dir).unwrap();
    let exe = marker_dir.join("plainname.exe");
    fs::write(&exe, b"fixture").unwrap();
    let refusal = consent_refusal_for_exe_in(&dir, &exe.to_string_lossy()).unwrap_err();
    assert!(refusal.contains("BattlEye"));
    // Basename-only callers cannot see the folder marker and allow it.
    assert!(consent_refusal_for_exe_in(&dir, "plainname.exe").is_ok());
    let _ = fs::remove_dir_all(&dir);
}
