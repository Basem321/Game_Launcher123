//! Persistent, DPAPI-protected Network Path settings and secret helpers.
//! Configuration and secret files are separate; corrupt files are never reset.

use radial_network_path::capability::CapabilityReport;
use radial_network_path::config::{EngineConfig, GameIntegrationProfile, IntegrationKind};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "network_path.json";
pub const SECRETS_FILE: &str = "network_path_secrets.json";

#[derive(Debug, Clone, Serialize)]
pub struct ProfileValidation {
    pub valid: bool,
    pub errors: Vec<String>,
    pub capability: CapabilityReport,
    pub activation_available: bool,
    pub activation_error: Option<String>,
    pub relay_profile: Option<String>,
    pub secret_configured: bool,
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CONFIG_FILE)
}

pub fn secrets_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SECRETS_FILE)
}

/// Missing file means conservative defaults; any present but invalid file is
/// rejected verbatim without rewriting it.
pub fn load_config_from(path: &Path) -> Result<EngineConfig, String> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(EngineConfig::default())
        }
        Err(error) => return Err(format!("network_path.json could not be read: {error}")),
    };
    EngineConfig::from_json(&raw).map_err(|error| format!("network_path.json rejected: {error}"))
}

fn candidate_config(
    config: &EngineConfig,
    profile: &GameIntegrationProfile,
) -> Result<EngineConfig, String> {
    let mut candidate = config.clone();
    if let Some(existing) = candidate
        .games
        .iter_mut()
        .find(|game| game.unique_id == profile.unique_id)
    {
        *existing = profile.clone();
    } else {
        candidate.games.push(profile.clone());
    }
    candidate.validate().map_err(|error| error.to_string())?;
    Ok(candidate)
}

fn validate_profile_against(
    config: &EngineConfig,
    secrets: &Path,
    profile: &GameIntegrationProfile,
) -> Result<ProfileValidation, String> {
    let mut errors = Vec::new();
    if let Err(error) = candidate_config(config, profile) {
        errors.push(error);
    }
    let mut activation_available = true;
    let mut activation_error = None;
    let mut secret_configured = false;
    if profile.integration == IntegrationKind::CustomRelay {
        let name = profile.relay_profile.as_deref().unwrap_or("");
        let relay = config.profiles.iter().find(|item| item.name == name);
        match relay {
            Some(relay) => {
                if let Err(error) = relay.validate_activation() {
                    activation_available = false;
                    activation_error = Some(error.to_string());
                }
                secret_configured = secret_is_configured(secrets, &relay.secret_ref)?;
            }
            None => {
                activation_available = false;
                activation_error = Some("referenced relay profile does not exist".into());
            }
        }
    }
    Ok(ProfileValidation {
        valid: errors.is_empty(),
        errors,
        capability: CapabilityReport::from_profile(profile),
        activation_available,
        activation_error,
        relay_profile: profile.relay_profile.clone(),
        secret_configured,
    })
}

pub fn validate_profile_in(
    config_file: &Path,
    secrets_file: &Path,
    profile: &GameIntegrationProfile,
) -> Result<ProfileValidation, String> {
    let config = load_config_from(config_file)?;
    validate_profile_against(&config, secrets_file, profile)
}

/// Merge a validated profile into `network_path.json`, preserving unrelated
/// top-level keys and refusing corrupt existing content.
pub fn save_profile_in(
    config_file: &Path,
    secrets_file: &Path,
    profile: &GameIntegrationProfile,
) -> Result<ProfileValidation, String> {
    let config = load_config_from(config_file)?;
    let validation = validate_profile_against(&config, secrets_file, profile)?;
    if !validation.valid {
        return Err(format!(
            "profile rejected: {}",
            validation.errors.join("; ")
        ));
    }
    let candidate = candidate_config(&config, profile)?;
    let value = serde_json::to_value(&candidate).map_err(|error| error.to_string())?;
    let known = value
        .as_object()
        .ok_or_else(|| "configuration serialization was not an object".to_owned())?
        .clone();
    crate::json_store::update_json_object(config_file, |object| {
        for (key, value) in &known {
            object.insert(key.clone(), value.clone());
        }
        Ok(())
    })?;
    Ok(validation)
}

mod secret_store;
mod summary;

pub use secret_store::{secret_is_configured, set_secret_to};
pub use summary::config_summary;

#[cfg(test)]
#[path = "network_path_store_tests.rs"]
mod tests;
