//! Read-only parser for the legacy plaintext `keys.json` credential file.
//! The C# launcher folded this file into DPAPI-protected `settings.json`;
//! Rust only fills still-empty credentials from it and never modifies it.

/// Credentials recovered from a legacy plaintext `keys.json` file.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct LegacyKeys {
    pub(super) igdb_client_id: Option<String>,
    pub(super) igdb_client_secret: Option<String>,
    pub(super) steam_grid_db_api_key: Option<String>,
}

/// Mirrors the C# `AppSettings.LoadKeyFile` key names: flat or nested under
/// an `igdb`/`twitch`/`steamgriddb` object, matched case-insensitively with
/// punctuation ignored. Values are used only when non-empty.
pub(super) fn parse_legacy_keys(raw: &str) -> LegacyKeys {
    fn normalize(value: &str) -> String {
        value
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    }
    fn read_string(value: &serde_json::Value, names: &[&str]) -> Option<String> {
        let object = value.as_object()?;
        for (key, entry) in object {
            if names.iter().any(|name| normalize(name) == normalize(key)) {
                if let Some(text) = entry.as_str().filter(|text| !text.trim().is_empty()) {
                    return Some(text.trim().to_owned());
                }
            }
        }
        None
    }
    fn search(value: &serde_json::Value, names: &[&str]) -> Option<String> {
        if let Some(found) = read_string(value, names) {
            return Some(found);
        }
        let nested_names = ["igdb", "igdbcredentials", "steamgriddb", "twitch"];
        if let Some(object) = value.as_object() {
            for (key, entry) in object {
                if nested_names.contains(&normalize(key).as_str()) {
                    if let Some(found) = read_string(entry, names) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }

    let Ok(root) = serde_json::from_str::<serde_json::Value>(raw) else {
        return LegacyKeys::default();
    };
    LegacyKeys {
        igdb_client_id: search(&root, &["igdbclientid", "twitchclientid", "clientid"]),
        igdb_client_secret: search(
            &root,
            &["igdbclientsecret", "twitchclientsecret", "clientsecret"],
        ),
        steam_grid_db_api_key: search(
            &root,
            &["steamgriddbapikey", "steamgriddbkey", "apikey", "key"],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_legacy_keys, LegacyKeys};

    #[test]
    fn legacy_keys_parse_flat_and_nested_forms() {
        let flat = parse_legacy_keys(
            r#"{"IgdbClientId":"id-one","IGDBClientSecret":"sec-one","SteamGridDbApiKey":"key-one"}"#,
        );
        assert_eq!(
            flat,
            LegacyKeys {
                igdb_client_id: Some("id-one".into()),
                igdb_client_secret: Some("sec-one".into()),
                steam_grid_db_api_key: Some("key-one".into()),
            }
        );

        let nested = parse_legacy_keys(
            r#"{"igdb":{"clientId":"id-two","clientSecret":"sec-two"},"SteamGridDB":{"api_key":"key-two"}}"#,
        );
        assert_eq!(nested.igdb_client_id.as_deref(), Some("id-two"));
        assert_eq!(nested.igdb_client_secret.as_deref(), Some("sec-two"));
        assert_eq!(nested.steam_grid_db_api_key.as_deref(), Some("key-two"));

        assert_eq!(parse_legacy_keys("not json"), LegacyKeys::default());
        assert_eq!(
            parse_legacy_keys(r#"{"IgdbClientId":"  "}"#),
            LegacyKeys::default()
        );
    }
}
