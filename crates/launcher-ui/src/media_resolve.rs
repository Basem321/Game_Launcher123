use super::media_dpapi::protect_dpapi;
use crate::launcher_settings::{data_dir, LauncherSettings};
use radial_media::cache::MediaPaths;
use radial_media::models::UreqTransport;
use radial_media::resolver::MediaResolver;
use radial_media::time::SystemClock;

pub(super) fn set_media_credentials_sync(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
    clear_igdb: bool,
    clear_sgdb: bool,
) -> Result<(), String> {
    let path = data_dir().join("settings.json");
    // Hold the artwork configuration lock across the settings write
    // AND the negative-cache invalidation below, so an in-flight
    // artwork request can never capture new credentials with the
    // old revision (or vice versa). Released at function exit.
    let _config_guard = crate::artwork_commands::lock_artwork_config();
    // BUG-090: locked atomic read-modify-write; corrupt settings refuse
    // the update (preserved) instead of being reset and losing every
    // stored credential, including the DPAPI blobs in this same file.
    crate::json_store::update_json_object(&path, |object| {
        if clear_igdb {
            object.remove("IgdbClientId");
            object.remove("IgdbClientSecretEncrypted");
            object.remove("IgdbClientSecret");
            object.insert(
                "IgdbCredentialsConfigured".into(),
                serde_json::Value::Bool(false),
            );
        } else {
            let id = igdb_client_id.trim();
            let secret = igdb_client_secret.trim();
            if !id.is_empty() {
                object.insert("IgdbClientId".into(), serde_json::json!(id));
            }
            if !secret.is_empty() {
                let encrypted = protect_dpapi(secret)
                    .ok_or_else(|| "Windows could not protect the IGDB credential".to_owned())?;
                object.insert(
                    "IgdbClientSecretEncrypted".into(),
                    serde_json::json!(encrypted),
                );
                object.remove("IgdbClientSecret");
                object.insert(
                    "IgdbCredentialsConfigured".into(),
                    serde_json::Value::Bool(true),
                );
            }
        }

        if clear_sgdb {
            object.remove("SteamGridDbApiKeyEncrypted");
            object.remove("SteamGridDbApiKey");
            object.insert(
                "SteamGridDbKeyConfigured".into(),
                serde_json::Value::Bool(false),
            );
        } else {
            let key = steam_grid_db_api_key.trim();
            if !key.is_empty() {
                let encrypted = protect_dpapi(key).ok_or_else(|| {
                    "Windows could not protect the SteamGridDB credential".to_owned()
                })?;
                object.insert(
                    "SteamGridDbApiKeyEncrypted".into(),
                    serde_json::json!(encrypted),
                );
                object.remove("SteamGridDbApiKey");
                object.insert(
                    "SteamGridDbKeyConfigured".into(),
                    serde_json::Value::Bool(true),
                );
            }
        }

        Ok(())
    })?;
    // Credential rotation invalidation MUST run before legacy
    // cleanup: the settings write above has already succeeded, so
    // the new configuration is live and stale negative records
    // must be invalidated regardless of whether obsolete legacy
    // storage cleanup succeeds. (Invalid key A -> valid key B
    // keeps hadSgdbKey=true, so presence alone cannot detect the
    // change; the generation bump does.) Positive artwork cache
    // files are untouched. No secret material is read or logged
    // here — only file presence is removed.
    let supplied = !igdb_client_id.trim().is_empty()
        || !igdb_client_secret.trim().is_empty()
        || !steam_grid_db_api_key.trim().is_empty();
    if supplied || clear_igdb || clear_sgdb {
        // Already holding the configuration lock (see above): use
        // the locked variant so bump + deletions stay atomic with
        // the settings write.
        crate::artwork_commands::clear_artwork_fail_records_locked(&data_dir().join("artwork"));
    }
    // BUG-089: clearing in settings must also clear the legacy plaintext
    // store, otherwise the load fallback resurrects the revoked key.
    // Runs LAST: its error is reported to the caller, but it can no
    // longer skip the invalidation above — credentials are saved
    // and the negative cache is already generation-invalidated.
    if clear_igdb || clear_sgdb {
        super::media_credentials::clear_legacy_keys(clear_igdb, clear_sgdb)?;
    }
    Ok(())
}

#[tauri::command]

pub(super) fn save_game_override_sync(
    unique_id: String,
    title: String,
    provider: String,
    match_id: String,
) -> Result<(), String> {
    if unique_id.trim().is_empty() || title.trim().is_empty() {
        return Err("A game ID and display name are required".to_owned());
    }
    let provider = provider.trim().to_ascii_lowercase();
    let match_id = match_id.trim();
    if !matches!(provider.as_str(), "steam" | "igdb" | "steamgriddb" | "sgdb") {
        return Err("Unknown media match provider".to_owned());
    }
    if match_id.parse::<u64>().map_or(true, |value| value == 0)
        || (provider == "steam" && match_id == "480")
    {
        return Err(match provider.as_str() {
            "steam" => "Steam App ID must be a positive numeric ID other than 480".to_owned(),
            _ => "Media match ID must be a positive numeric ID".to_owned(),
        });
    }
    let path = data_dir().join("overrides.json");
    // BUG-090: locked atomic update; corrupt overrides are preserved and
    // refused instead of being reset (which lost every Fix-Match entry).
    let title_owned = title.trim().to_owned();
    let provider_owned = provider.clone();
    let match_owned = match_id.to_owned();
    let uid_owned = unique_id.clone();
    crate::json_store::update_json_object(&path, |overrides| {
        let entry = overrides
            .entry(uid_owned.clone())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if let Some(old_app_id) = entry.as_str().map(str::to_owned) {
            *entry = serde_json::json!({ "AppId": old_app_id });
        }
        let object = entry
            .as_object_mut()
            .ok_or_else(|| "override entry must be an object or legacy app ID".to_owned())?;
        object.insert("DisplayName".to_owned(), serde_json::json!(title_owned));
        match provider_owned.as_str() {
            "steam" => {
                object.insert("AppId".to_owned(), serde_json::json!(match_owned));
                object.remove("IgdbGameId");
                object.remove("SteamGridDbGameId");
            }
            "igdb" => {
                object.insert("IgdbGameId".to_owned(), serde_json::json!(match_owned));
            }
            "steamgriddb" | "sgdb" => {
                object.insert(
                    "SteamGridDbGameId".to_owned(),
                    serde_json::json!(match_owned),
                );
            }
            _ => unreachable!(),
        }
        Ok(())
    })?;

    let cache_key = unique_id.trim();
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut resolver = create_media_resolver(&clock, &transport);
    resolver.on_rescan_game(cache_key, cache_key);
    // A manual match supersedes earlier automatic failures for
    // this game, including the card-artwork negative cache.
    crate::artwork_commands::clear_artwork_fail_record(
        &data_dir().join("artwork"),
        &crate::artwork_commands::cache_stem(cache_key),
    );
    Ok(())
}

/// Artwork-only resolver access: resolves media (including
/// manual Fix Match overrides) server-side so the card artwork
/// pipeline never needs URLs or paths from the frontend.
pub(crate) fn resolve_card_media_sync(
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
) -> radial_media::models::MediaResult {
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut resolver = create_media_resolver(&clock, &transport);
    resolver.resolve(
        unique_id,
        name,
        (!steam_app_id.trim().is_empty()).then_some(steam_app_id.trim()),
    )
}

pub(super) fn resolve_media_for_game(
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
    rescan: bool,
) -> Result<serde_json::Value, String> {
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut resolver = create_media_resolver(&clock, &transport);
    let cache_key = if unique_id.trim().is_empty() {
        name.trim()
    } else {
        unique_id.trim()
    };
    if rescan {
        resolver.on_rescan_game(unique_id, cache_key);
        // Explicit Rescan Media also retries keyless card artwork.
        crate::artwork_commands::clear_artwork_fail_record(
            &data_dir().join("artwork"),
            &crate::artwork_commands::cache_stem(cache_key),
        );
    }
    let media = resolver.resolve(
        unique_id,
        name,
        (!steam_app_id.trim().is_empty()).then_some(steam_app_id.trim()),
    );
    serde_json::to_value(media).map_err(|error| error.to_string())
}

pub(super) fn create_media_resolver<'a>(
    clock: &'a SystemClock,
    transport: &'a UreqTransport,
) -> MediaResolver<'a> {
    let settings = LauncherSettings::load(&data_dir());
    let mut credentials = super::media_credentials::load_media_credentials();
    credentials.media_proxy_url = normalize_proxy_url(&settings.media_proxy_url);
    MediaResolver::load(
        MediaPaths::from_dir(data_dir()),
        credentials,
        clock,
        transport,
        &media_sleep,
    )
}

pub(super) fn media_sleep(millis: i64) {
    if millis > 0 {
        std::thread::sleep(std::time::Duration::from_millis(millis as u64));
    }
}

#[cfg(test)]
#[path = "media_resolve_tests.rs"]
mod tests;

pub(super) fn normalize_proxy_url(raw: &str) -> String {
    let value = raw.trim();
    if value.is_empty() || value.ends_with('/') {
        value.to_owned()
    } else {
        format!("{value}/")
    }
}
