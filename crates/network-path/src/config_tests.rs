use crate::config::*;
use std::net::SocketAddr;

fn addr(port: u16) -> SocketAddr {
    format!("127.0.0.1:{port}").parse().unwrap()
}

#[test]
fn defaults_are_disabled_and_conservative() {
    let config = EngineConfig::default();
    assert!(!config.enabled);
    assert_eq!(config.limits.max_paths, 2);
    assert_eq!(config.limits.max_fec_group, 0);
    config.validate().unwrap();
}

#[test]
fn remote_definition_activation_allows_unicast_and_rejects_invalid_peers() {
    let mut profile = RelayProfile {
        name: "test".into(),
        secret_ref: "key".into(),
        paths: vec![PathConfig {
            path_id: 1,
            local_bind: addr(0),
            peer: "192.0.2.1:9000".parse().unwrap(),
        }],
        ..Default::default()
    };
    profile.max_duplication_paths = 1;
    profile.validate(&ResourceLimits::default()).unwrap();
    profile.validate_activation().unwrap();
    profile.paths[0].peer = addr(9000);
    profile.validate_activation().unwrap();
    profile.paths[0].peer = "224.0.0.1:9000".parse().unwrap();
    assert!(profile.validate_activation().is_err());
    profile.paths[0].peer = "0.0.0.0:9000".parse().unwrap();
    assert!(profile.validate_activation().is_err());
}

#[test]
fn relay_rejects_public_bind_and_packet_loop() {
    assert!(validate_relay_endpoints("0.0.0.0:9000".parse().unwrap(), addr(9001)).is_err());
    assert!(validate_relay_endpoints(addr(9000), addr(9000)).is_err());
    validate_relay_endpoints(addr(9000), "192.0.2.1:9001".parse().unwrap()).unwrap();
}

#[test]
fn unsupported_game_cannot_be_enabled() {
    let config = EngineConfig {
        games: vec![GameIntegrationProfile {
            unique_id: "neutral".into(),
            enabled: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(config.validate().is_err());
}
