use super::media_dpapi::unprotect_dpapi;
use crate::launcher_settings::data_dir;

/// Resolves one stored secret: DPAPI value when present (failure is
/// explicit, never silently downgraded to plaintext), else the legacy
/// plaintext field. Returns `(value, unprotect_failed)`.
fn resolve_stored_secret(
    object: &serde_json::Map<String, serde_json::Value>,
    encrypted_key: &str,
    plain_key: &str,
) -> (Option<String>, bool) {
    if let Some(encoded) = object
        .get(encrypted_key)
        .and_then(serde_json::Value::as_str)
    {
        if !encoded.trim().is_empty() {
            return match unprotect_dpapi(encoded) {
                Some(value) => (Some(value), false),
                None => (None, true),
            };
        }
    }
    match object.get(plain_key).and_then(serde_json::Value::as_str) {
        Some(value) if !value.is_empty() => (Some(value.to_owned()), false),
        _ => (None, false),
    }
}

/// `(igdb_failed, steamgriddb_failed)` for credential-status surfacing
/// (BUG-089): stored DPAPI blobs that cannot be decrypted under the
/// current Windows user (e.g. settings.json moved to another account).
pub(super) fn dpapi_unprotect_failures() -> (bool, bool) {
    let path = data_dir().join("settings.json");
    let Some(object) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| value.as_object().cloned())
    else {
        return (false, false);
    };
    (
        resolve_stored_secret(&object, "IgdbClientSecretEncrypted", "IgdbClientSecret").1,
        resolve_stored_secret(&object, "SteamGridDbApiKeyEncrypted", "SteamGridDbApiKey").1,
    )
}

/// Removes cleared credentials from the legacy plaintext `keys.json`
/// so a user clear cannot be undone by the legacy fallback (BUG-089).
/// Key matching mirrors `parse_legacy_keys` (case-insensitive, nested).
pub(super) fn clear_legacy_keys(clear_igdb: bool, clear_sgdb: bool) -> Result<(), String> {
    let path = data_dir().join("keys.json");
    if !path.exists() {
        return Ok(());
    }
    crate::json_store::update_json_object(&path, |obj| {
        let mut root = serde_json::Value::Object(obj.clone());
        strip_legacy_keys(&mut root, clear_igdb, clear_sgdb);
        if let serde_json::Value::Object(new_obj) = root {
            *obj = new_obj;
        }
        Ok(())
    })?;
    Ok(())
}

fn strip_legacy_keys(value: &mut serde_json::Value, clear_igdb: bool, clear_sgdb: bool) {
    fn strip(value: &mut serde_json::Value, names: &[&str]) {
        match value {
            serde_json::Value::Object(map) => {
                map.retain(|key, _| !names.iter().any(|n| key.eq_ignore_ascii_case(n)));
                for child in map.values_mut() {
                    strip(child, names);
                }
            }
            serde_json::Value::Array(items) => {
                for child in items.iter_mut() {
                    strip(child, names);
                }
            }
            _ => {}
        }
    }
    if clear_igdb {
        strip(
            value,
            &[
                "IgdbClientId",
                "IgdbClientSecret",
                "igdb_client_id",
                "igdb_client_secret",
            ],
        );
    }
    if clear_sgdb {
        strip(
            value,
            &[
                "SteamGridDbApiKey",
                "steam_grid_db_api_key",
                "steamgriddbapikey",
                "steamgriddbkey",
            ],
        );
    }
}

pub(super) fn load_media_credentials() -> radial_media::models::MediaCredentials {
    let mut credentials = radial_media::default_credentials();
    let path = data_dir().join("settings.json");
    let Some(object) = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|value| value.as_object().cloned())
    else {
        return credentials;
    };

    if let Some(token) = object
        .get("MediaProxyToken")
        .and_then(serde_json::Value::as_str)
        .filter(|t| !t.trim().is_empty())
    {
        credentials.media_proxy_token = token.trim().to_owned();
    }
    if let Some(id) = object
        .get("IgdbClientId")
        .and_then(serde_json::Value::as_str)
    {
        if !id.trim().is_empty() {
            credentials.igdb_client_id = id.trim().to_owned();
        }
    }
    // BUG-089: an encrypted value that fails DPAPI unprotection is an
    // explicit failure â€” never silently fall back to a stale plaintext
    // field or legacy keys.json for that credential. The failure is
    // surfaced via `dpapi_unprotect_failures()` in credential status.
    let (secret, igdb_failed) =
        resolve_stored_secret(&object, "IgdbClientSecretEncrypted", "IgdbClientSecret");
    if let Some(secret) = secret {
        credentials.igdb_client_secret = secret;
    }
    let (key, sgdb_failed) =
        resolve_stored_secret(&object, "SteamGridDbApiKeyEncrypted", "SteamGridDbApiKey");
    if let Some(key) = key {
        credentials.steam_grid_db_api_key = key;
    }
    // Explicit user clears (`*Configured: false` written by the clear
    // paths) must never be resurrected from legacy keys.json.
    let igdb_cleared = object
        .get("IgdbCredentialsConfigured")
        .and_then(serde_json::Value::as_bool)
        == Some(false);
    let sgdb_cleared = object
        .get("SteamGridDbKeyConfigured")
        .and_then(serde_json::Value::as_bool)
        == Some(false);

    // Legacy plaintext `keys.json` migration (read-only): the former launcher
    // folded this file into DPAPI-protected `settings.json`. Only fill
    // credentials that are still empty so saved settings always win.
    if !igdb_failed
        && !sgdb_failed
        && (credentials.igdb_client_id.is_empty()
            || credentials.igdb_client_secret.is_empty()
            || credentials.steam_grid_db_api_key.is_empty())
    {
        if let Ok(raw) = std::fs::read_to_string(data_dir().join("keys.json")) {
            let legacy = super::media_legacy_keys::parse_legacy_keys(&raw);
            if credentials.igdb_client_id.is_empty() && !igdb_cleared {
                credentials.igdb_client_id = legacy.igdb_client_id.unwrap_or_default();
            }
            if credentials.igdb_client_secret.is_empty() && !igdb_cleared && !igdb_failed {
                credentials.igdb_client_secret = legacy.igdb_client_secret.unwrap_or_default();
            }
            if credentials.steam_grid_db_api_key.is_empty() && !sgdb_cleared && !sgdb_failed {
                credentials.steam_grid_db_api_key =
                    legacy.steam_grid_db_api_key.unwrap_or_default();
            }
        }
    }
    credentials
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undecryptable_dpapi_is_explicit_failure_not_plaintext_fallback() {
        let mut object = serde_json::Map::new();
        object.insert(
            "IgdbClientSecretEncrypted".into(),
            serde_json::json!("dpapi:v1:aGVsbG8="),
        );
        object.insert(
            "IgdbClientSecret".into(),
            serde_json::json!("stale-plaintext"),
        );
        let (value, failed) =
            resolve_stored_secret(&object, "IgdbClientSecretEncrypted", "IgdbClientSecret");
        assert!(failed);
        assert!(value.is_none(), "stale plaintext must not be used");

        object.remove("IgdbClientSecretEncrypted");
        let (value, failed) =
            resolve_stored_secret(&object, "IgdbClientSecretEncrypted", "IgdbClientSecret");
        assert!(!failed);
        assert_eq!(value.as_deref(), Some("stale-plaintext"));
    }

    #[test]
    fn stripping_cleared_legacy_keys_preserves_others() {
        let mut value = serde_json::json!({
            "IgdbClientId": "id-1",
            "nested": {"igdb_client_secret": "s3cr3t", "other": 1},
            "SteamGridDbApiKey": "k1",
            "unrelated": true
        });
        strip_legacy_keys(&mut value, true, false);
        assert!(value.get("IgdbClientId").is_none());
        assert!(value["nested"].get("igdb_client_secret").is_none());
        assert_eq!(value["nested"]["other"], serde_json::json!(1));
        assert_eq!(value["SteamGridDbApiKey"], serde_json::json!("k1"));
        strip_legacy_keys(&mut value, false, true);
        assert!(value.get("SteamGridDbApiKey").is_none());
        assert_eq!(value["unrelated"], serde_json::json!(true));
    }
}
