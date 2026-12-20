//! Shared read-only anti-cheat consent policy for Lower the Ping! and Guard.
//!
//! Reads the per-game consents stored in `lower_ping_remote.json` without
//! mutating or resetting the file. Any unreadable, oversized, corrupt, or
//! unversioned store fails closed for detected anti-cheat games. Ordinary
//! games are never refused and consent is never granted automatically.

use super::anti_cheat::{exe_stem, AntiCheatProvider, AntiCheatRegistry};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub const REMOTE_CONSENT_FILE: &str = "lower_ping_remote.json";
const SCHEMA_VERSION: u32 = 1;
const MAX_STORE_BYTES: u64 = 256 * 1024;
const MAX_CONSENTS: usize = 256;

#[derive(Debug, Clone, Deserialize)]
struct StoredConsent {
    #[serde(default)]
    exe_stem: String,
    #[serde(default)]
    providers: Vec<String>,
    #[serde(default)]
    acknowledged: bool,
}

#[derive(Debug, Deserialize)]
struct StoredPeer {
    host: String,
    port: u16,
    public_key: String,
    fingerprint: String,
}

#[derive(Debug, Deserialize)]
struct StoredRemoteFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    peer: Option<StoredPeer>,
    #[serde(default)]
    game_consents: BTreeMap<String, StoredConsent>,
}

fn valid_text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn valid_fingerprint(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn validate_consent(key: &str, consent: &StoredConsent) -> Result<(), String> {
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

fn load_consents(data_dir: &Path) -> Result<BTreeMap<String, StoredConsent>, String> {
    let path = data_dir.join(REMOTE_CONSENT_FILE);
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(_) => return Err("lower_ping_remote.json could not be read".to_owned()),
    };
    if metadata.len() > MAX_STORE_BYTES {
        return Err("lower_ping_remote.json exceeds the size limit and was not reset".to_owned());
    }
    let raw = fs::read_to_string(&path)
        .map_err(|_| "lower_ping_remote.json could not be read".to_owned())?;
    if raw.len() as u64 > MAX_STORE_BYTES {
        return Err("lower_ping_remote.json exceeds the size limit and was not reset".to_owned());
    }
    let file: StoredRemoteFile = serde_json::from_str(&raw)
        .map_err(|_| "lower_ping_remote.json is corrupt and was not reset".to_owned())?;
    if file.schema_version != SCHEMA_VERSION {
        return Err("lower_ping_remote.json schema_version is unsupported".to_owned());
    }
    if let Some(peer) = &file.peer {
        if !valid_text(&peer.host, 253)
            || peer.port == 0
            || !valid_text(&peer.public_key, 64)
            || !valid_fingerprint(&peer.fingerprint)
        {
            return Err("lower_ping_remote.json contains an invalid relay peer".to_owned());
        }
    }
    if file.game_consents.len() > MAX_CONSENTS {
        return Err("lower_ping_remote.json exceeds the consent limit".to_owned());
    }
    for (key, consent) in &file.game_consents {
        validate_consent(key, consent)?;
    }
    Ok(file.game_consents)
}

fn detected_providers(exe: &str) -> Vec<&'static AntiCheatProvider> {
    let registry = AntiCheatRegistry::shipped();
    let mut ids = BTreeSet::new();
    for provider in registry.for_game_path(Path::new(exe)) {
        ids.insert(provider.id.clone());
    }
    for provider in registry.for_game_identifier(exe) {
        ids.insert(provider.id.clone());
    }
    for provider in registry.for_process(exe) {
        ids.insert(provider.id.clone());
    }
    registry
        .providers
        .iter()
        .filter(|provider| ids.contains(&provider.id))
        .collect()
}

fn consent_covers(consent: &StoredConsent, provider_ids: &BTreeSet<String>) -> bool {
    consent.acknowledged
        && provider_ids
            .iter()
            .all(|id| consent.providers.iter().any(|stored| stored == id))
}

fn matching_consent(
    consents: &BTreeMap<String, StoredConsent>,
    key: &str,
    stem: &str,
    provider_ids: &BTreeSet<String>,
) -> bool {
    let direct = consents
        .get(key)
        .is_some_and(|consent| consent_covers(consent, provider_ids));
    direct
        || consents
            .values()
            .any(|consent| consent.exe_stem == stem && consent_covers(consent, provider_ids))
}

fn refusal_message(providers: &[&AntiCheatProvider]) -> String {
    let names: Vec<&str> = providers
        .iter()
        .map(|provider| provider.name.as_str())
        .collect();
    format!(
        "Anti-cheat protection detected ({}). Lower the Ping! and Guard refuse to engage for this game unless you review the warning in Advanced -> Lower the Ping! and opt in for this game. No automatic opt-in.",
        names.join(", ")
    )
}

/// Returns `Err` when an anti-cheat provider is detected for `exe` and no
/// explicit per-game consent covers every detected provider. `None` for the
/// data directory means no stored consent is available (detected games are
/// refused; ordinary games are unaffected).
pub fn consent_refusal_for_exe_opt(data_dir: Option<&Path>, exe: &str) -> Result<(), String> {
    let providers = detected_providers(exe);
    if providers.is_empty() {
        return Ok(());
    }
    let stem = exe_stem(exe);
    let key = format!("exe:{stem}");
    let ids: BTreeSet<String> = providers
        .iter()
        .map(|provider| provider.id.clone())
        .collect();
    let consents = match data_dir {
        Some(dir) => load_consents(dir)?,
        None => BTreeMap::new(),
    };
    if matching_consent(&consents, &key, &stem, &ids) {
        Ok(())
    } else {
        Err(refusal_message(&providers))
    }
}

pub fn consent_refusal_for_exe_in(data_dir: &Path, exe: &str) -> Result<(), String> {
    consent_refusal_for_exe_opt(Some(data_dir), exe)
}

#[cfg(test)]
#[path = "anti_cheat_consent_tests.rs"]
mod tests;
