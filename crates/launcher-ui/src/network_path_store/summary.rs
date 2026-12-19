//! Safe Network Path configuration summary (booleans and labels only).

use super::secret_is_configured;
use radial_network_path::capability::CapabilityReport;
use radial_network_path::config::EngineConfig;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

/// Safe status summary: secret labels and configured booleans only.
pub fn config_summary(config: &EngineConfig, secrets_file: &Path) -> Result<Value, String> {
    let mut configured: HashMap<String, bool> = HashMap::new();
    for profile in &config.profiles {
        let flag = secret_is_configured(secrets_file, &profile.secret_ref)?;
        configured.insert(profile.secret_ref.clone(), flag);
    }
    let profiles: Vec<Value> = config
        .profiles
        .iter()
        .map(|profile| {
            let activation = profile.validate_activation();
            json!({
                "name": profile.name,
                "secret_ref": profile.secret_ref,
                "secret_configured": configured.get(&profile.secret_ref).copied().unwrap_or(false),
                "path_count": profile.paths.len(),
                "scheduling": profile.scheduling,
                "max_duplication_paths": profile.max_duplication_paths,
                "activation_available": activation.is_ok(),
                "activation_error": activation.err().map(|error| error.to_string()),
            })
        })
        .collect();
    let games: Vec<Value> = config
        .games
        .iter()
        .map(|game| {
            let secret_configured = game
                .relay_profile
                .as_deref()
                .and_then(|name| config.profiles.iter().find(|item| item.name == name))
                .and_then(|profile| configured.get(&profile.secret_ref).copied())
                .unwrap_or(false);
            json!({
                "unique_id": game.unique_id,
                "executable_identity": game.executable_identity,
                "integration": game.integration,
                "mode": game.mode,
                "max_paths": game.max_paths,
                "enabled": game.enabled,
                "relay_profile": game.relay_profile,
                "capability": CapabilityReport::from_profile(game),
                "secret_configured": secret_configured,
            })
        })
        .collect();
    Ok(json!({
        "schema_version": config.schema_version,
        "engine_enabled": config.enabled,
        "limits": config.limits,
        "profiles": profiles,
        "games": games,
    }))
}
