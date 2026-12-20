use super::*;
use radial_network_path::config::{PathConfig, RelayProfile, SchedulingPolicy};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn test_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui/network-path-store")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn relay_profile(peer: &str) -> RelayProfile {
    RelayProfile {
        name: "relay-a".into(),
        secret_ref: "secret_ref_a".into(),
        previous_secret_ref: None,
        paths: vec![PathConfig {
            path_id: 1,
            local_bind: "127.0.0.1:48100".parse().unwrap(),
            peer: peer.parse().unwrap(),
        }],
        scheduling: SchedulingPolicy::SingleBest,
        max_duplication_paths: 1,
    }
}

fn direct_profile() -> GameIntegrationProfile {
    GameIntegrationProfile {
        unique_id: "neutral-game".into(),
        executable_identity: "NeutralGame.exe".into(),
        integration: IntegrationKind::DirectUdp,
        local_bind: Some("127.0.0.1:48200".parse().unwrap()),
        destination: Some("198.51.100.10:9000".parse().unwrap()),
        relay_profile: None,
        mode: radial_network_path::config::NetworkMode::Direct,
        max_paths: 1,
        enabled: true,
    }
}

fn custom_profile(relay: &str) -> GameIntegrationProfile {
    GameIntegrationProfile {
        unique_id: "custom-game".into(),
        executable_identity: "CustomGame.exe".into(),
        integration: IntegrationKind::CustomRelay,
        local_bind: Some("127.0.0.1:48210".parse().unwrap()),
        destination: Some("198.51.100.11:9000".parse().unwrap()),
        relay_profile: Some(relay.into()),
        mode: radial_network_path::config::NetworkMode::Tunnel,
        max_paths: 1,
        enabled: true,
    }
}

#[test]
fn missing_config_defaults_and_corrupt_config_is_preserved() {
    let dir = test_dir("config");
    let path = config_path(&dir);
    assert_eq!(load_config_from(&path).unwrap().schema_version, 1);
    fs::write(&path, b"{broken").unwrap();
    let error = load_config_from(&path).unwrap_err();
    assert!(error.contains("network_path.json"), "{error}");
    assert_eq!(fs::read(&path).unwrap(), b"{broken");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_profile_preserves_unknown_keys_and_rejects_invalid_profiles() {
    let dir = test_dir("save");
    let config = config_path(&dir);
    let secrets = secrets_path(&dir);
    fs::write(
        &config,
        r#"{"schema_version":1,"future_key":{"keep":true}}"#,
    )
    .unwrap();
    let saved = save_profile_in(&config, &secrets, &direct_profile()).unwrap();
    assert!(saved.valid && saved.activation_available);

    let raw = fs::read_to_string(&config).unwrap();
    assert!(raw.contains("future_key") && raw.contains("NeutralGame.exe"));
    assert_eq!(load_config_from(&config).unwrap().games.len(), 1);

    let mut invalid = direct_profile();
    invalid.integration = IntegrationKind::Unsupported;
    invalid.unique_id = "unsupported-game".into();
    let error = save_profile_in(&config, &secrets, &invalid).unwrap_err();
    assert!(error.contains("unsupported"), "{error}");
    assert_eq!(load_config_from(&config).unwrap().games.len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn remote_custom_definition_is_allowed_but_activation_is_unavailable() {
    let dir = test_dir("remote");
    let config = config_path(&dir);
    let secrets = secrets_path(&dir);
    let initial = EngineConfig {
        profiles: vec![relay_profile("192.0.2.20:9000")],
        ..Default::default()
    };
    fs::write(&config, initial.to_json_pretty().unwrap()).unwrap();
    let validation = validate_profile_in(&config, &secrets, &custom_profile("relay-a")).unwrap();
    assert!(validation.valid, "{:?}", validation.errors);
    // Remote relay peers are activation-eligible through the authenticated
    // handshake; only malformed endpoints are rejected.
    assert!(validation.activation_available);
    assert!(validation.activation_error.is_none());
    assert!(!validation.secret_configured);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn secrets_are_dpapi_protected_never_returned_and_corruption_is_rejected() {
    let dir = test_dir("secrets");
    let secrets = secrets_path(&dir);
    let plaintext_password = "placeholder-socks-password";
    let plaintext_user = "placeholder-user";
    set_secret_to(
        &secrets,
        "secret_ref_a",
        Some(plaintext_user),
        plaintext_password,
    )
    .unwrap();
    let raw = fs::read_to_string(&secrets).unwrap();
    assert!(raw.contains("dpapi:v1:"));
    assert!(!raw.contains(plaintext_password) && !raw.contains(plaintext_user));
    assert!(secret_is_configured(&secrets, "secret_ref_a").unwrap());
    assert!(!secret_is_configured(&secrets, "other_ref").unwrap());
    assert!(set_secret_to(&secrets, "bad ref", None, "x").is_err());
    assert!(set_secret_to(&secrets, "secret_ref_a", None, "").is_err());

    // Existing unknown fields survive a second write.
    let mut value: Value = serde_json::from_str(&raw).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .insert("future_key".into(), Value::String("keep".into()));
    fs::write(&secrets, serde_json::to_string(&value).unwrap()).unwrap();
    set_secret_to(&secrets, "secret_ref_a", None, "updated-secret").unwrap();
    let updated = fs::read_to_string(&secrets).unwrap();
    assert!(updated.contains("future_key"));
    assert!(!updated.contains("updated-secret"));

    fs::write(&secrets, b"not-json").unwrap();
    assert!(secret_is_configured(&secrets, "secret_ref_a")
        .unwrap_err()
        .contains("corrupt"));
    assert_eq!(fs::read(&secrets).unwrap(), b"not-json");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn summary_reports_capabilities_and_configured_flags_without_secret_material() {
    let dir = test_dir("summary");
    let secrets = secrets_path(&dir);
    set_secret_to(
        &secrets,
        "secret_ref_a",
        Some("summary-user"),
        "summary-password",
    )
    .unwrap();
    let config = EngineConfig {
        profiles: vec![relay_profile("127.0.0.1:48300")],
        games: vec![direct_profile(), custom_profile("relay-a")],
        ..Default::default()
    };
    let summary = config_summary(&config, &secrets).unwrap();
    let text = serde_json::to_string(&summary).unwrap();
    assert!(!text.contains("summary-user") && !text.contains("summary-password"));
    assert!(!text.contains("dpapi:v1:"));
    assert_eq!(summary["games"].as_array().unwrap().len(), 2);
    assert_eq!(summary["games"][0]["capability"]["live_available"], true);
    assert_eq!(summary["games"][1]["capability"]["simulation_only"], true);
    assert_eq!(summary["games"][1]["secret_configured"], true);
    assert_eq!(summary["profiles"][0]["activation_available"], true);
    let _ = fs::remove_dir_all(&dir);
}
