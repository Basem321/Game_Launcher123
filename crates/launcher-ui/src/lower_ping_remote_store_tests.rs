use super::*;
use radial_network_path::remote::{encode_key, RelayLink};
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

fn link(host: &str) -> String {
    RelayLink {
        host: host.into(),
        port: 41820,
        server_public_key: [9u8; 32],
    }
    .to_uri()
}

#[test]
fn missing_file_is_default_and_import_requires_fingerprint_confirmation() {
    let d = dir("lower-ping-remote-store-import");
    assert_eq!(load_remote_from(&d).unwrap(), RemoteFile::default());
    let imported = import_link_in(&d, &link("relay.example.com")).unwrap();
    let peer = imported.peer.as_ref().unwrap();
    assert!(!peer.confirmed);
    assert_eq!(peer.fingerprint.len(), 64);
    assert!(import_link_in(&d, "http://bad").is_err());
    assert!(confirm_peer_in(&d, "0000").is_err());
    let confirmed = confirm_peer_in(&d, &peer.fingerprint.to_uppercase()).unwrap();
    assert!(confirmed.peer.as_ref().unwrap().confirmed);
    let stored = stored_peer_in(&d).unwrap().unwrap();
    assert_eq!(stored.1.host, "relay.example.com");
    let removed = remove_peer_in(&d).unwrap();
    assert!(removed.peer.is_none());
    assert!(stored_peer_in(&d).unwrap().is_none());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn client_identity_is_dpapi_protected_and_stable() {
    let d = dir("lower-ping-remote-store-identity");
    assert!(client_public_only_in(&d).unwrap().is_none());
    let first = load_or_create_client_identity_in(&d).unwrap();
    let raw = fs::read_to_string(client_secret_path(&d)).unwrap();
    assert!(raw.contains("dpapi:v1:"));
    assert!(!raw.contains(&encode_key(&first.secret_bytes())));
    let second = load_or_create_client_identity_in(&d).unwrap();
    assert_eq!(first.public_key(), second.public_key());
    let (public, fp) = client_public_only_in(&d).unwrap().unwrap();
    assert_eq!(public, first.public_key_encoded());
    assert_eq!(fp, fingerprint(&first.public_key()));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn corrupt_files_are_preserved_and_unknown_keys_survive_writes() {
    let d = dir("lower-ping-remote-store-corrupt");
    let path = remote_path(&d);
    fs::write(&path, b"{broken").unwrap();
    assert!(load_remote_from(&d).is_err());
    assert!(import_link_in(&d, &link("relay.example.com")).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"{broken");

    fs::write(&path, r#"{"schema_version":1,"future_key":"keep"}"#).unwrap();
    import_link_in(&d, &link("relay.example.com")).unwrap();
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["future_key"], "keep");

    let secret_path = client_secret_path(&d);
    fs::write(&secret_path, b"{broken").unwrap();
    assert!(load_or_create_client_identity_in(&d).is_err());
    assert_eq!(fs::read(&secret_path).unwrap(), b"{broken");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn consent_round_trips_and_validates_entries() {
    let d = dir("lower-ping-remote-store-consent");
    let consent = GameConsent {
        exe_stem: "game".into(),
        providers: vec!["easy_anti_cheat".into()],
        acknowledged: true,
    };
    set_consent_in(&d, "game-1", Some(consent.clone())).unwrap();
    assert_eq!(
        load_remote_from(&d).unwrap().game_consents["game-1"],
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
    assert!(load_remote_from(&d).unwrap().game_consents.is_empty());
    let _ = fs::remove_dir_all(&d);
}
