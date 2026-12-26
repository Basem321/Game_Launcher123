pub mod artwork_select;
pub mod cache;
pub mod failure_cache;
pub mod migration;
pub mod models;
pub mod online;
pub mod resolved_ids;
pub mod resolver;
pub mod sources;
pub mod steam_queue;
pub mod time;
pub mod transport;
pub mod worker_client;
pub mod worker_parse;
pub(crate) mod worker_parse_sgdb;

#[cfg(test)]
mod api_client_resolver_tests;
#[cfg(test)]
mod api_client_support;
#[cfg(test)]
mod api_client_tests;
#[cfg(test)]
mod first_install_tests;

pub mod secrets {
    include!(concat!(env!("OUT_DIR"), "/secrets_generated.rs"));
}

use models::MediaCredentials;

pub fn default_credentials() -> MediaCredentials {
    let mut credentials = MediaCredentials {
        igdb_client_id: secrets::DEFAULT_IGDB_CLIENT_ID.to_owned(),
        igdb_client_secret: secrets::DEFAULT_IGDB_CLIENT_SECRET.to_owned(),
        steam_grid_db_api_key: secrets::DEFAULT_STEAMGRIDDB_API_KEY.to_owned(),
    };
    apply_env_overrides(&mut credentials, |name| std::env::var(name).ok());
    credentials
}

/// Environment overrides sit between compile-time `Secrets.rs` defaults and
/// DPAPI-encrypted user settings (which the launcher applies afterwards and
/// which always win): `RADIAL_IGDB_CLIENT_ID`, `RADIAL_IGDB_CLIENT_SECRET`,
/// `RADIAL_STEAMGRIDDB_API_KEY`. Empty values never clear a credential.
/// These are a developer-only own-key path; normal builds use the online
/// media service and ship with no keys.
fn apply_env_overrides(
    credentials: &mut MediaCredentials,
    lookup: impl Fn(&str) -> Option<String>,
) {
    let overlay = |name: &str, target: &mut String| {
        if let Some(value) = lookup(name).filter(|v| !v.trim().is_empty()) {
            *target = value.trim().to_owned();
        }
    };
    overlay("RADIAL_IGDB_CLIENT_ID", &mut credentials.igdb_client_id);
    overlay(
        "RADIAL_IGDB_CLIENT_SECRET",
        &mut credentials.igdb_client_secret,
    );
    overlay(
        "RADIAL_STEAMGRIDDB_API_KEY",
        &mut credentials.steam_grid_db_api_key,
    );
}

#[cfg(test)]
mod tests {
    use super::{apply_env_overrides, default_credentials};
    use crate::models::MediaCredentials;

    #[test]
    fn env_overrides_fill_and_replace_but_never_clear_credentials() {
        let mut credentials = MediaCredentials {
            igdb_client_id: "built-in-id".into(),
            igdb_client_secret: String::new(),
            steam_grid_db_api_key: "built-in-key".into(),
        };
        apply_env_overrides(&mut credentials, |name| match name {
            "RADIAL_IGDB_CLIENT_ID" => Some("env-id".into()),
            "RADIAL_IGDB_CLIENT_SECRET" => Some("env-secret".into()),
            "RADIAL_STEAMGRIDDB_API_KEY" => Some("  ".into()),
            _ => None,
        });
        assert_eq!(credentials.igdb_client_id, "env-id");
        assert_eq!(credentials.igdb_client_secret, "env-secret");
        assert_eq!(
            credentials.steam_grid_db_api_key, "built-in-key",
            "blank env values must not clear an existing credential"
        );

        // With no env vars set, defaults equal the compile-time placeholders.
        let defaults = default_credentials();
        assert!(!defaults.igdb_client_id.contains("env-id"));
    }
}
