use super::*;
use serde_json::Value;
use std::collections::BTreeMap;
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

#[test]
fn missing_file_is_default_and_unknown_keys_survive_writes() {
    let d = dir("lower-ping-consent-store-default");
    assert_eq!(load_consent_from(&d).unwrap(), ConsentFile::default());
    let path = consent_path(&d);
    fs::write(&path, r#"{"schema_version":1,"future_key":"keep"}"#).unwrap();
    set_consent_in(
        &d,
        "game-1",
        Some(GameConsent {
            exe_stem: "game".into(),
            providers: vec!["easy_anti_cheat".into()],
            acknowledged: true,
        }),
    )
    .unwrap();
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["future_key"], "keep");
    assert_eq!(saved["schema_version"], 1);
    assert_eq!(saved["game_consents"]["game-1"]["exe_stem"], "game");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn corrupt_and_oversized_files_are_preserved_and_rejected() {
    let d = dir("lower-ping-consent-store-corrupt");
    let path = consent_path(&d);
    fs::write(&path, b"{broken").unwrap();
    assert!(load_consent_from(&d).is_err());
    assert!(set_consent_in(&d, "game-1", None).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"{broken");

    fs::write(&path, vec![b'x'; 300 * 1024]).unwrap();
    let error = load_consent_from(&d).unwrap_err();
    assert!(error.contains("lower_ping_remote.json"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn legacy_peer_files_load_and_new_writes_keep_only_consent_schema() {
    let d = dir("lower-ping-consent-store-legacy");
    let path = consent_path(&d);
    fs::write(
        &path,
        r#"{"schema_version":1,"peer":{"host":"h","port":1,"public_key":"k","fingerprint":"f"},"game_consents":{}}"#,
    )
    .unwrap();
    let loaded = load_consent_from(&d).unwrap();
    assert!(loaded.game_consents.is_empty());
    save_consent_to(&d, &loaded).unwrap();
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(saved.get("peer").is_some());
    assert_eq!(saved["schema_version"], 1);
    assert!(saved["game_consents"].is_object());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn consent_round_trips_and_validates_entries() {
    let d = dir("lower-ping-consent-store-roundtrip");
    let consent = GameConsent {
        exe_stem: "game".into(),
        providers: vec!["easy_anti_cheat".into()],
        acknowledged: true,
    };
    set_consent_in(&d, "game-1", Some(consent.clone())).unwrap();
    assert_eq!(
        load_consent_from(&d).unwrap().game_consents["game-1"],
        consent
    );
    assert!(set_consent_in(
        &d,
        "bad",
        Some(GameConsent {
            exe_stem: "bad\nname".into(),
            providers: vec![],
            acknowledged: true
        })
    )
    .is_err());
    set_consent_in(&d, "game-1", None).unwrap();
    assert!(load_consent_from(&d).unwrap().game_consents.is_empty());

    let unsupported = ConsentFile {
        schema_version: 2,
        game_consents: BTreeMap::new(),
    };
    assert!(validate_consent_file(&unsupported).is_err());
    let _ = fs::remove_dir_all(&d);
}
