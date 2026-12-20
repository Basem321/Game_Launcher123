use super::*;
use crate::config::RelayConfig;
use radial_network_path::remote::ClientIdentity;
use std::sync::atomic::{AtomicU64, Ordering};

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "radial-relay-files-{}-{}-{}",
        std::process::id(),
        label,
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

#[test]
fn keygen_refuses_overwrite_and_never_echoes_the_secret() {
    let dir = temp_dir("keygen");
    let output = keygen(&dir, "relay.example.com", 41820, None).unwrap();
    assert!(output.contains("public_key:"));
    assert!(output.contains("fingerprint:"));
    assert!(output.contains("radial-relay://"));
    let secret = read_secret_file(&dir.join(RELAY_KEY_FILE)).unwrap();
    let identity = ServerIdentity::from_secret(secret);
    assert!(output.contains(&encode_key(&identity.public_key())));
    assert!(!output.contains(&encode_key(&secret)));
    assert!(output.contains(&fingerprint(&identity.public_key())));
    let link_text = output
        .lines()
        .find_map(|line| line.strip_prefix("link: "))
        .unwrap();
    let parsed = RelayLink::parse(link_text).unwrap();
    assert_eq!(parsed.server_public_key, identity.public_key());
    assert_eq!(parsed.host, "relay.example.com");
    assert_eq!(parsed.port, 41820);

    let before = fs::read_to_string(dir.join(RELAY_KEY_FILE)).unwrap();
    let refused = keygen(&dir, "relay.example.com", 41820, None).unwrap_err();
    assert!(refused.contains("refusing to overwrite"));
    assert_eq!(
        before,
        fs::read_to_string(dir.join(RELAY_KEY_FILE)).unwrap()
    );
    // Existing relay.toml is not clobbered when re-running into a dir.
    let configured = RelayConfig {
        public_host: "edge.example.com".into(),
        public_port: 42000,
        ..Default::default()
    };
    let dir2 = temp_dir("keygen2");
    fs::create_dir_all(&dir2).unwrap();
    fs::write(dir2.join(RELAY_CONFIG_FILE), configured.to_toml().unwrap()).unwrap();
    keygen(&dir2, "other.example.com", 41820, None).unwrap();
    assert_eq!(read_config(&dir2).unwrap(), configured);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn add_client_round_trips_and_validation_rejects_bad_keys() {
    let dir = temp_dir("clients");
    keygen(&dir, "relay.example.com", 41820, None).unwrap();
    let client = ClientIdentity::generate().unwrap();
    let encoded = encode_key(&client.public_key());
    let message = add_client(&dir, "owner-pc", &encoded).unwrap();
    assert!(message.contains("owner-pc") && message.contains("1 total"));
    assert!(add_client(&dir, "owner-pc", &encoded).is_err());
    let second = encode_key(&ClientIdentity::generate().unwrap().public_key());
    add_client(&dir, "laptop", &second).unwrap();
    let clients = read_clients(&dir).unwrap();
    assert_eq!(clients.clients.len(), 2);
    assert!(clients
        .lookup_map()
        .unwrap()
        .contains_key(&client.public_key()));
    assert!(add_client(&dir, "third", "not-a-key").is_err());
    assert_eq!(read_clients(&dir).unwrap().clients.len(), 2);
    let checked = check(&dir).unwrap();
    assert!(checked.contains("2 authorized client(s)"));
    assert!(checked.contains("previous key absent"));
    let link_text = link(&dir).unwrap();
    assert!(link_text.contains("fingerprint:") && link_text.contains("link: radial-relay://"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rotation_requires_distinct_key_and_previous_key_is_loaded() {
    let dir = temp_dir("rotation");
    keygen(&dir, "relay.example.com", 41820, None).unwrap();
    let (current, previous) = read_server_keys(&dir).unwrap();
    assert!(previous.is_none());
    write_previous_key_for_test(&dir, &current.secret_bytes()).unwrap();
    assert!(write_previous_key_for_test(&dir, &current.secret_bytes()).is_err());
    assert!(read_server_keys(&dir).unwrap_err().contains("identical"));
    let next = ServerIdentity::generate().unwrap();
    fs::write(
        dir.join(RELAY_PREVIOUS_KEY_FILE),
        encode_key(&next.secret_bytes()),
    )
    .unwrap();
    let (current, previous) = read_server_keys(&dir).unwrap();
    assert_eq!(
        previous.unwrap().public_key(),
        ServerIdentity::from_secret(next.secret_bytes()).public_key()
    );
    assert_ne!(current.public_key(), next.public_key());
    assert!(check(&dir).unwrap().contains("previous key present"));
    let _ = fs::remove_dir_all(&dir);
}
