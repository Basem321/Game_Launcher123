//! Persistence for per-game anti-cheat consents. The legacy filename
//! `lower_ping_remote.json` and schema `{schema_version, game_consents}` are
//! kept so existing stores and Guard's read-only policy keep working; legacy
//! keys such as `peer` are ignored and unrelated keys are preserved.

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONSENT_FILE: &str = "lower_ping_remote.json";
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConsent {
    pub exe_stem: String,
    pub providers: Vec<String>,
    pub acknowledged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentFile {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub game_consents: BTreeMap<String, GameConsent>,
}

impl Default for ConsentFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            game_consents: BTreeMap::new(),
        }
    }
}

pub fn consent_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CONSENT_FILE)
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

pub fn validate_consent_file(file: &ConsentFile) -> Result<(), String> {
    if file.schema_version != SCHEMA_VERSION {
        return Err("lower_ping_remote.json schema_version is unsupported".to_owned());
    }
    for (key, consent) in &file.game_consents {
        validate_consent(key, consent)?;
    }
    Ok(())
}

/// Missing file means defaults; any present but corrupt/invalid file is
/// rejected verbatim and never rewritten or reset. Legacy keys such as
/// `peer` are ignored.
pub fn load_consent_from(data_dir: &Path) -> Result<ConsentFile, String> {
    let raw = match fs::read_to_string(consent_path(data_dir)) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ConsentFile::default())
        }
        Err(_) => return Err("lower_ping_remote.json could not be read".to_owned()),
    };
    if raw.len() > 256 * 1024 {
        return Err("lower_ping_remote.json exceeds the size limit and was not reset".to_owned());
    }
    let file: ConsentFile = serde_json::from_str(&raw)
        .map_err(|_| "lower_ping_remote.json is corrupt and was not reset".to_owned())?;
    validate_consent_file(&file)?;
    Ok(file)
}

pub fn save_consent_to(data_dir: &Path, file: &ConsentFile) -> Result<(), String> {
    validate_consent_file(file)?;
    let consents = serde_json::to_value(&file.game_consents).map_err(|error| error.to_string())?;
    crate::json_store::update_json_object(&consent_path(data_dir), |object| {
        object.insert("schema_version".into(), json!(SCHEMA_VERSION));
        object.insert("game_consents".into(), consents.clone());
        Ok(())
    })
    .map(|_| ())
}

#[cfg(test)]
pub fn set_consent_in(
    data_dir: &Path,
    key: &str,
    consent: Option<GameConsent>,
) -> Result<(), String> {
    let mut file = load_consent_from(data_dir)?;
    match consent {
        Some(consent) => {
            validate_consent(key, &consent)?;
            file.game_consents.insert(key.to_owned(), consent);
        }
        None => {
            file.game_consents.remove(key);
        }
    }
    save_consent_to(data_dir, &file)
}

#[cfg(test)]
#[path = "lower_ping_consent_store_tests.rs"]
mod tests;
