use super::*;
use crate::lower_ping_consent_store::set_consent_in;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn anti_cheat_exe() -> String {
    r"C:\Games\easyanticheat\Game.exe".to_owned()
}

#[test]
fn ordinary_games_need_no_consent_and_are_not_refused() {
    let d = dir("lower-ping-consent-ordinary");
    assert!(consent_refusal_for_exe_in(&d, r"C:\Games\Sync\sync.exe").is_ok());
    let status = game_status_in(&d, "sync-1", r"C:\Games\Sync\sync.exe").unwrap();
    assert!(!status.consent_required);
    assert!(status.consented);
    assert!(status.providers.is_empty());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn detected_anti_cheat_refuses_until_explicit_per_game_opt_in() {
    let d = dir("lower-ping-consent-refusal");
    let exe = anti_cheat_exe();
    let status = game_status_in(&d, "easy-1", &exe).unwrap();
    assert!(status.consent_required);
    assert!(!status.consented);
    assert_eq!(status.providers[0].id, "easy_anti_cheat");
    let refusal = consent_refusal_for_exe_in(&d, &exe).unwrap_err();
    assert!(refusal.contains("Easy Anti-Cheat"));
    assert!(refusal.contains("No automatic opt-in"));

    let ids: Vec<String> = status.providers.iter().map(|p| p.id.clone()).collect();
    assert!(set_game_consent_in(&d, "easy-1", &exe, true, false, &ids).is_err());
    assert!(set_game_consent_in(&d, "easy-1", &exe, true, true, &[]).is_err());
    let wrong = vec!["vanguard".to_owned()];
    assert!(set_game_consent_in(&d, "easy-1", &exe, true, true, &wrong).is_err());
    assert!(consent_refusal_for_exe_in(&d, &exe).is_err());

    let saved = set_game_consent_in(&d, "easy-1", &exe, true, true, &ids).unwrap();
    assert!(saved.consented);
    assert!(consent_refusal_for_exe_in(&d, &exe).is_ok());

    // Consent is per game executable stem: a different game stays refused.
    let other = r"C:\Games\easyanticheat_other\Other.exe";
    let other_status = game_status_in(&d, "other-1", other).unwrap();
    assert!(other_status.consent_required);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn withdrawal_is_immediate_and_corrupt_store_fails_closed() {
    let d = dir("lower-ping-consent-withdraw");
    let exe = anti_cheat_exe();
    let ids = vec!["easy_anti_cheat".to_owned()];
    set_game_consent_in(&d, "easy-1", &exe, true, true, &ids).unwrap();
    assert!(consent_refusal_for_exe_in(&d, &exe).is_ok());
    let withdrawn = set_game_consent_in(&d, "easy-1", &exe, false, false, &[]).unwrap();
    assert!(!withdrawn.consented);
    assert!(consent_refusal_for_exe_in(&d, &exe).is_err());

    // Withdrawal works even if the cached status previously existed.
    set_game_consent_in(&d, "easy-1", &exe, true, true, &ids).unwrap();
    fs::write(d.join("lower_ping_remote.json"), b"{corrupt").unwrap();
    assert!(consent_refusal_for_exe_in(&d, &exe).is_err());
    let status = game_status_in(&d, "easy-1", &exe).unwrap();
    assert!(!status.consented);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn legacy_peer_store_loads_without_granting_anti_cheat_consent() {
    let d = dir("lower-ping-consent-peer");
    fs::write(
        d.join("lower_ping_remote.json"),
        r#"{"schema_version":1,"peer":{"host":"relay.example.com","port":41820,"public_key":"AAAA","fingerprint":"00"},"game_consents":{}}"#,
    )
    .unwrap();
    assert!(consent_refusal_for_exe_in(&d, &anti_cheat_exe()).is_err());
    let loaded = load_consent_from(&d).unwrap();
    assert!(loaded.game_consents.is_empty());

    set_consent_in(
        &d,
        "unused",
        Some(GameConsent {
            exe_stem: "game".into(),
            providers: vec!["easy_anti_cheat".into()],
            acknowledged: true,
        }),
    )
    .unwrap();
    assert!(consent_refusal_for_exe_in(&d, &anti_cheat_exe()).is_ok());
    let saved: Value =
        serde_json::from_str(&fs::read_to_string(d.join("lower_ping_remote.json")).unwrap())
            .unwrap();
    assert_eq!(saved["game_consents"]["unused"]["exe_stem"], "game");
    assert!(saved["game_consents"].is_object());
    let _ = fs::remove_dir_all(&d);
}
