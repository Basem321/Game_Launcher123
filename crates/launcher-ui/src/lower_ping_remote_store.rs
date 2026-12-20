//! New-file persistence for Lower the Ping! remote peer state and per-game
//! anti-cheat consents. Existing `network_path*.json` schemas never change.
//! The client X25519 secret lives only DPAPI-protected in
//! `lower_ping_client_secret.json` and is never returned to the frontend.
use crate::media_dpapi::{protect_dpapi, unprotect_dpapi};
use radial_network_path::remote::{decode_key, encode_key, fingerprint, ClientIdentity, RelayLink};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
pub const REMOTE_FILE: &str = "lower_ping_remote.json";
pub const CLIENT_SECRET_FILE: &str = "lower_ping_client_secret.json";
pub const RESULTS_FILE: &str = "lower_ping_results.json";
const SCHEMA_VERSION: u32 = 1;
const DPAPI_PREFIX: &str = "dpapi:v1:";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredPeer {
    pub host: String,
    pub port: u16,
    pub public_key: String,
    pub fingerprint: String,
    #[serde(default)]
    pub confirmed: bool,
}

impl StoredPeer {
    pub fn from_link(link: &RelayLink) -> Self {
        Self {
            host: link.host.clone(),
            port: link.port,
            public_key: encode_key(&link.server_public_key),
            fingerprint: link.fingerprint(),
            confirmed: false,
        }
    }

    pub fn link(&self) -> Result<RelayLink, String> {
        let key = decode_key(&self.public_key)
            .map_err(|_| "stored relay public key is invalid".to_owned())?;
        let link = RelayLink {
            host: self.host.clone(),
            port: self.port,
            server_public_key: key,
        };
        let canonical = RelayLink::parse(&link.to_uri())
            .map_err(|_| "stored relay peer is invalid".to_owned())?;
        if canonical.fingerprint() != self.fingerprint
            || encode_key(&canonical.server_public_key) != self.public_key
        {
            return Err("stored relay fingerprint does not match its public key".to_owned());
        }
        Ok(canonical)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConsent {
    pub exe_stem: String,
    pub providers: Vec<String>,
    pub acknowledged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteFile {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub peer: Option<StoredPeer>,
    #[serde(default)]
    pub game_consents: BTreeMap<String, GameConsent>,
}

impl Default for RemoteFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            peer: None,
            game_consents: BTreeMap::new(),
        }
    }
}

pub fn remote_path(data_dir: &Path) -> PathBuf {
    data_dir.join(REMOTE_FILE)
}
pub fn client_secret_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CLIENT_SECRET_FILE)
}

fn valid_text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn validate_consent(key: &str, consent: &GameConsent) -> Result<(), String> {
    if !valid_text(key, 128) || !valid_text(&consent.exe_stem, 64) {
        return Err("lower_ping_remote.json contains an invalid consent entry".to_owned());
    }
    if consent.providers.len() > 32
        || consent
            .providers
            .iter()
            .any(|provider| !valid_text(provider, 64))
    {
        return Err("lower_ping_remote.json contains invalid consent providers".to_owned());
    }
    Ok(())
}

pub fn validate_remote_file(file: &RemoteFile) -> Result<(), String> {
    if file.schema_version != SCHEMA_VERSION {
        return Err("lower_ping_remote.json schema_version is unsupported".to_owned());
    }
    if let Some(peer) = &file.peer {
        peer.link()?;
    }
    for (key, consent) in &file.game_consents {
        validate_consent(key, consent)?;
    }
    Ok(())
}

/// Missing file means defaults; any present but corrupt/invalid file is
/// rejected verbatim and never rewritten or reset.
pub fn load_remote_from(data_dir: &Path) -> Result<RemoteFile, String> {
    let raw = match fs::read_to_string(remote_path(data_dir)) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(RemoteFile::default())
        }
        Err(_) => return Err("lower_ping_remote.json could not be read".to_owned()),
    };
    if raw.len() > 256 * 1024 {
        return Err("lower_ping_remote.json exceeds the size limit and was not reset".to_owned());
    }
    let file: RemoteFile = serde_json::from_str(&raw)
        .map_err(|_| "lower_ping_remote.json is corrupt and was not reset".to_owned())?;
    validate_remote_file(&file)?;
    Ok(file)
}

pub fn save_remote_to(data_dir: &Path, file: &RemoteFile) -> Result<(), String> {
    validate_remote_file(file)?;
    let peer = serde_json::to_value(&file.peer).map_err(|error| error.to_string())?;
    let consents = serde_json::to_value(&file.game_consents).map_err(|error| error.to_string())?;
    crate::json_store::update_json_object(&remote_path(data_dir), |object| {
        object.insert("schema_version".into(), json!(SCHEMA_VERSION));
        object.insert("peer".into(), peer.clone());
        object.insert("game_consents".into(), consents.clone());
        Ok(())
    })
    .map(|_| ())
}

pub fn import_link_in(data_dir: &Path, raw_link: &str) -> Result<RemoteFile, String> {
    let link = RelayLink::parse(raw_link)
        .map_err(|_| "relay link is invalid; expected radial-relay://<key>@host:port".to_owned())?;
    let mut file = load_remote_from(data_dir)?;
    file.peer = Some(StoredPeer::from_link(&link));
    save_remote_to(data_dir, &file)?;
    Ok(file)
}

pub fn confirm_peer_in(data_dir: &Path, fingerprint_typed: &str) -> Result<RemoteFile, String> {
    let typed = fingerprint_typed.trim();
    if typed.is_empty() || typed.len() > 128 {
        return Err("type the displayed fingerprint to confirm the relay peer".to_owned());
    }
    let mut file = load_remote_from(data_dir)?;
    let peer = file
        .peer
        .as_ref()
        .ok_or_else(|| "no relay link has been imported".to_owned())?;
    let link = peer.link()?;
    let expected = link.fingerprint();
    if !typed.eq_ignore_ascii_case(&expected) {
        return Err("fingerprint does not match the imported relay link".to_owned());
    }
    let peer = file.peer.as_mut().expect("peer checked above");
    peer.fingerprint = expected;
    peer.confirmed = true;
    save_remote_to(data_dir, &file)?;
    Ok(file)
}

pub fn remove_peer_in(data_dir: &Path) -> Result<RemoteFile, String> {
    if !remote_path(data_dir).exists() {
        return Ok(RemoteFile::default());
    }
    let mut file = load_remote_from(data_dir)?;
    if file.peer.is_none() {
        return Ok(file);
    }
    file.peer = None;
    save_remote_to(data_dir, &file)?;
    Ok(file)
}

pub fn stored_peer_in(data_dir: &Path) -> Result<Option<(StoredPeer, RelayLink)>, String> {
    let file = load_remote_from(data_dir)?;
    match file.peer {
        Some(peer) => {
            let link = peer.link()?;
            Ok(Some((peer, link)))
        }
        None => Ok(None),
    }
}

fn parse_client_identity(raw: &str) -> Result<ClientIdentity, String> {
    if raw.len() > 32 * 1024 {
        return Err("lower_ping_client_secret.json is corrupt and was not reset".to_owned());
    }
    let value: Value = serde_json::from_str(raw)
        .map_err(|_| "lower_ping_client_secret.json is corrupt and was not reset".to_owned())?;
    let object = value
        .as_object()
        .ok_or_else(|| "lower_ping_client_secret.json is corrupt and was not reset".to_owned())?;
    if object.get("schema_version").and_then(Value::as_u64) != Some(u64::from(SCHEMA_VERSION)) {
        return Err("lower_ping_client_secret.json schema_version is unsupported".to_owned());
    }
    let stored = object
        .get("client_secret")
        .and_then(Value::as_str)
        .filter(|value| value.starts_with(DPAPI_PREFIX))
        .ok_or_else(|| "lower_ping_client_secret.json is corrupt and was not reset".to_owned())?;
    let encoded = unprotect_dpapi(stored)
        .ok_or_else(|| "stored client identity could not be unprotected".to_owned())?;
    ClientIdentity::from_encoded(&encoded)
        .map_err(|_| "stored client identity is invalid".to_owned())
}

/// Loads the persistent client identity or creates it on first use. The
/// secret is only ever written DPAPI-protected; only the public key is
/// exposed by callers.
pub fn load_or_create_client_identity_in(data_dir: &Path) -> Result<ClientIdentity, String> {
    let path = client_secret_path(data_dir);
    match fs::read_to_string(&path) {
        Ok(raw) => parse_client_identity(&raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let identity = ClientIdentity::generate()
                .map_err(|_| "client identity generation failed".to_owned())?;
            let protected = protect_dpapi(&encode_key(&identity.secret_bytes()))
                .filter(|value| value.starts_with(DPAPI_PREFIX))
                .ok_or_else(|| "DPAPI protection of the client identity failed".to_owned())?;
            crate::json_store::update_json_object(&path, |object| {
                object.insert("schema_version".into(), json!(SCHEMA_VERSION));
                object.insert("client_secret".into(), Value::String(protected.clone()));
                Ok(())
            })?;
            let loaded =
                parse_client_identity(&fs::read_to_string(&path).map_err(|_| {
                    "lower_ping_client_secret.json could not be read back".to_owned()
                })?)?;
            if loaded.public_key() != identity.public_key() {
                return Err("client identity verification failed after saving".to_owned());
            }
            Ok(loaded)
        }
        Err(_) => Err("lower_ping_client_secret.json could not be read".to_owned()),
    }
}

pub fn client_public_only_in(data_dir: &Path) -> Result<Option<(String, String)>, String> {
    let path = client_secret_path(data_dir);
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .map_err(|_| "lower_ping_client_secret.json could not be read".to_owned())?;
    let identity = parse_client_identity(&raw)?;
    Ok(Some((
        identity.public_key_encoded(),
        fingerprint(&identity.public_key()),
    )))
}
#[cfg(test)]
pub fn set_consent_in(
    data_dir: &Path,
    key: &str,
    consent: Option<GameConsent>,
) -> Result<(), String> {
    let mut file = load_remote_from(data_dir)?;
    match consent {
        Some(consent) => {
            validate_consent(key, &consent)?;
            file.game_consents.insert(key.to_owned(), consent);
        }
        None => {
            file.game_consents.remove(key);
        }
    }
    save_remote_to(data_dir, &file)
}

#[cfg(test)]
#[path = "lower_ping_remote_store_tests.rs"]
mod tests;
