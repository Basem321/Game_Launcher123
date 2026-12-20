//! File helpers for relay keygen, client enrollment, link output, and load.
//! Secret key files are written with restrictive permissions and never echoed.

use crate::config::{AuthorizedClients, ClientEntry, RelayConfig};
use crate::{CLIENTS_FILE, RELAY_CONFIG_FILE, RELAY_KEY_FILE, RELAY_PREVIOUS_KEY_FILE};
use radial_network_path::remote::{decode_key, encode_key, fingerprint, RelayLink, ServerIdentity};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn link_for(config: &RelayConfig, public_key: &[u8; 32]) -> Result<String, String> {
    let link = RelayLink {
        host: config.public_host.clone(),
        port: config.public_port,
        server_public_key: *public_key,
    };
    // Reuse the shared link parser to validate host/port and round-trip.
    RelayLink::parse(&link.to_uri())
        .map(|parsed| parsed.to_uri())
        .map_err(|error| error.to_string())
}

pub fn write_new_secret_file(path: &Path, secret: &[u8; 32]) -> Result<(), String> {
    let text = encode_key(secret);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|_| format!("could not create {}", display_name(path)))?;
    file.write_all(text.as_bytes())
        .and_then(|_| file.write_all(b"\n"))
        .and_then(|_| file.sync_all())
        .map_err(|_| format!("could not write {}", display_name(path)))?;
    Ok(())
}

pub fn read_secret_file(path: &Path) -> Result<[u8; 32], String> {
    let raw = fs::read_to_string(path)
        .map_err(|_| format!("{} is missing or unreadable", display_name(path)))?;
    let trimmed = raw.trim();
    decode_key(trimmed).map_err(|_| format!("{} is not a valid relay key file", display_name(path)))
}

pub fn read_server_keys(dir: &Path) -> Result<(ServerIdentity, Option<ServerIdentity>), String> {
    let current = ServerIdentity::from_secret(read_secret_file(&dir.join(RELAY_KEY_FILE))?);
    let previous_path = dir.join(RELAY_PREVIOUS_KEY_FILE);
    let previous = if previous_path.exists() {
        Some(ServerIdentity::from_secret(read_secret_file(
            &previous_path,
        )?))
    } else {
        None
    };
    if previous
        .as_ref()
        .is_some_and(|prev| prev.public_key() == current.public_key())
    {
        return Err("previous and current relay keys are identical".into());
    }
    Ok((current, previous))
}

pub fn read_config(dir: &Path) -> Result<RelayConfig, String> {
    let raw = fs::read_to_string(dir.join(RELAY_CONFIG_FILE))
        .map_err(|_| "relay.toml is missing or unreadable".to_owned())?;
    RelayConfig::from_toml(&raw)
}

pub fn read_clients(dir: &Path) -> Result<AuthorizedClients, String> {
    let raw = fs::read_to_string(dir.join(CLIENTS_FILE))
        .map_err(|_| "authorized_clients.toml is missing or unreadable".to_owned())?;
    AuthorizedClients::from_toml(&raw)
}

pub fn keygen(dir: &Path, host: &str, port: u16, listen: Option<&str>) -> Result<String, String> {
    fs::create_dir_all(dir).map_err(|_| "could not create relay data directory".to_owned())?;
    let key_path = dir.join(RELAY_KEY_FILE);
    if key_path.exists() {
        return Err("refusing to overwrite existing relay_key.txt".into());
    }
    if port == 0 {
        return Err("port cannot be zero".into());
    }
    let mut config = RelayConfig {
        public_host: host.into(),
        public_port: port,
        ..Default::default()
    };
    if let Some(bind) = listen {
        config.listen = bind.into();
    }
    config.validate()?;
    let identity = ServerIdentity::generate().map_err(|error| error.to_string())?;
    write_new_secret_file(&key_path, &identity.secret_bytes())?;
    let config_path = dir.join(RELAY_CONFIG_FILE);
    if !config_path.exists() {
        fs::write(&config_path, config.to_toml()?)
            .map_err(|_| "could not write relay.toml".to_owned())?;
    }
    let clients_path = dir.join(CLIENTS_FILE);
    if !clients_path.exists() {
        fs::write(&clients_path, "clients = []\n")
            .map_err(|_| "could not write authorized_clients.toml".to_owned())?;
    }
    let public = identity.public_key();
    let link = link_for(&config, &public)?;
    Ok(format!(
        "Relay key generated (relay_key.txt is secret; never commit or share it).\npublic_key: {}\nfingerprint: {}\nlink: {}\nNext: run `radial-relay add-client` with the launcher's client public key.",
        encode_key(&public),
        fingerprint(&public),
        link
    ))
}

pub fn add_client(dir: &Path, name: &str, public_key: &str) -> Result<String, String> {
    let path = dir.join(CLIENTS_FILE);
    let raw = fs::read_to_string(&path)
        .map_err(|_| "authorized_clients.toml is missing or unreadable".to_owned())?;
    let mut clients = AuthorizedClients::from_toml(&raw)?;
    let key = decode_key(public_key)
        .map_err(|_| "client public key is not valid base64url".to_owned())?;
    clients.add(name, &encode_key(&key))?;
    let updated = toml::to_string_pretty(&clients)
        .map_err(|_| "could not encode authorized_clients.toml".to_owned())?;
    AuthorizedClients::from_toml(&updated)
        .map_err(|_| "updated authorized_clients.toml failed validation".to_owned())?;
    fs::write(&path, updated).map_err(|_| "could not write authorized_clients.toml".to_owned())?;
    Ok(format!(
        "Added authorized client {name} ({} total).",
        clients.clients.len()
    ))
}

pub fn link(dir: &Path) -> Result<String, String> {
    let config = read_config(dir)?;
    let (identity, _) = read_server_keys(dir)?;
    let public = identity.public_key();
    let link = link_for(&config, &public)?;
    Ok(format!(
        "fingerprint: {}\nlink: {link}",
        fingerprint(&public)
    ))
}

pub fn check(dir: &Path) -> Result<String, String> {
    let config = read_config(dir)?;
    let (identity, previous) = read_server_keys(dir)?;
    let clients = read_clients(dir)?;
    let map = clients.lookup_map()?;
    let public = identity.public_key();
    let _ = crate::policy::DestinationPolicy::from_config(&config)?;
    Ok(format!(
        "Relay configuration OK: public_key {}, fingerprint {}, {} authorized client(s), previous key {}, listen {}, max_sessions {}.",
        encode_key(&public),
        fingerprint(&public),
        map.len(),
        if previous.is_some() { "present" } else { "absent" },
        config.listen,
        config.max_sessions
    ))
}

pub fn write_previous_key_for_test(dir: &Path, secret: &[u8; 32]) -> Result<PathBuf, String> {
    let path = dir.join(RELAY_PREVIOUS_KEY_FILE);
    write_new_secret_file(&path, secret)?;
    Ok(path)
}

pub fn client_public_from_encoded(encoded: &str) -> Result<[u8; 32], String> {
    decode_key(encoded).map_err(|_| "client public key is not valid base64url".to_owned())
}

pub fn client_entry(name: &str, key: &[u8; 32]) -> ClientEntry {
    ClientEntry {
        name: name.into(),
        public_key: encode_key(key),
    }
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("relay file")
        .to_owned()
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
