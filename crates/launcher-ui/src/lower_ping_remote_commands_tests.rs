use super::*;
use crate::features::FeaturesConfig;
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
fn remote_mutations_require_opt_in_and_unconfirmed_peers_are_refused() {
    let off = FeaturesConfig::default();
    assert!(!off.lower_ping_remote);
    assert!(ensure_remote(&off).is_err());
    let on = FeaturesConfig {
        lower_ping_remote: true,
        ..Default::default()
    };
    assert!(ensure_remote(&on).is_ok());

    let d = dir("lower-ping-remote-commands");
    assert!(confirmed_peer(&d).unwrap_err().contains("no relay link"));
    let link = RelayLink {
        host: "relay.example.com".into(),
        port: 41820,
        server_public_key: [3u8; 32],
    };
    store::import_link_in(&d, &link.to_uri()).unwrap();
    assert!(confirmed_peer(&d)
        .unwrap_err()
        .contains("confirm this peer"));
    store::confirm_peer_in(&d, &link.fingerprint()).unwrap();
    let (confirmed, peer) = confirmed_peer(&d).unwrap();
    assert_eq!(confirmed, link);
    assert!(peer.confirmed);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn resolver_rejects_unsafe_host_inputs_and_status_is_honest() {
    for (host, port) in [("", 41820), ("bad host", 41820), ("relay.example.com", 0)] {
        assert!(resolve(host, port).is_err(), "{host}:{port}");
    }
    assert!(resolve("127.0.0.1", 41820).is_ok());
    assert!(STATUS_NOTE.contains("fails open to direct routing"));
    assert!(STATUS_NOTE.contains("no kernel driver"));
    assert!(STATUS_NOTE.contains("lower_ping_results.json"));
    assert!(STATUS_NOTE.contains("no ping improvement is claimed"));
}

#[test]
fn steering_status_says_needs_guard_when_guard_is_not_running() {
    let reason = steering_reason(true, false);
    assert!(reason.starts_with("Needs Guard"));
    assert!(!reason.contains("Active"));
    assert!(reason.contains("Direct routing stays in use"));
    assert!(steering_reason(true, true).contains("IPv4 UDP only"));
    assert!(steering_reason(false, true).contains("not present"));
}
