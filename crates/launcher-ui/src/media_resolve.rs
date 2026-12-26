pub(super) use super::media_override::persist_override;
use crate::launcher_settings::data_dir;
use radial_media::cache::MediaPaths;
use radial_media::models::UreqTransport;
use radial_media::resolver::MediaResolver;
use radial_media::time::SystemClock;
use radial_media::worker_client::CircuitBreaker;

#[cfg(test)]
pub(super) fn set_media_credentials_sync(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
    clear_igdb: bool,
    clear_sgdb: bool,
) -> Result<(), String> {
    use crate::media_dpapi::protect_dpapi;
    let path = data_dir().join("settings.json");
    // Shared settings transaction boundary first (same lock order as
    // every other settings.json writer), then the artwork configuration
    // lock across the settings write AND the negative-cache invalidation
    // below, so an in-flight artwork request can never capture new
    // credentials with the old revision (or vice versa). Released at
    // function exit.
    let _settings_tx = crate::settings_tx::lock_settings_transaction()?;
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
    // Persisted under the artwork stem lock, invalidating the
    // positive association and resolver caches only when the match
    // really changed (cleared under the same lock).
    let cache_key = unique_id.trim().to_owned();
    persist_override(
        &data_dir(),
        &unique_id,
        &title,
        &provider,
        match_id,
        &|| {
            let clock = SystemClock;
            let transport = UreqTransport;
            let mut resolver = create_media_resolver(&clock, &transport);
            resolver.on_rescan_game(&cache_key, &cache_key);
        },
    )?;

    let cache_key = unique_id.trim();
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
    let root = data_dir();
    if let Some(base) = crate::companion_commands::media_inheritance_base(&root, unique_id) {
        return resolve_own_card_media_sync(&base.unique_id, &base.name, &base.steam_app_id);
    }
    resolve_own_card_media_sync(unique_id, name, steam_app_id)
}

pub(crate) fn resolve_own_card_media_sync(
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
) -> radial_media::models::MediaResult {
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut resolver = create_media_resolver(&clock, &transport);
    let mut media = resolver.resolve(
        unique_id,
        name,
        (!steam_app_id.trim().is_empty()).then_some(steam_app_id.trim()),
    );
    let root = data_dir();
    let overrides = radial_media::cache::load_overrides(&root.join("overrides.json"));
    let override_entry = overrides.get(unique_id.trim());
    let override_title = override_entry
        .map(|entry| entry.display_name.trim())
        .filter(|title| !title.is_empty());
    let effective_title = override_title.unwrap_or(name.trim());
    let own_app_id = override_entry
        .map(|entry| entry.app_id.trim())
        .filter(|id| !id.is_empty())
        .unwrap_or(steam_app_id.trim());
    if !super::media_name_cover::has_usable_art(&media, own_app_id) {
        if let Some(found) =
            super::media_name_cover::strict_name_keyed_cover(&root, name, effective_title)
        {
            radial_media::cache::append_media_log(
                &root.join("logs").join("media_lookup.log"),
                name,
                "IGDB (name-keyed cache)",
                &format!(
                    "cover belongs to '{}' (strict title match)",
                    found.matched_title
                ),
                &clock,
            );
            media.cover_url = found.cover_url;
        }
    }
    media
}

pub(super) fn resolve_media_for_game(
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
    rescan: bool,
) -> Result<serde_json::Value, String> {
    if let Some(base) = crate::companion_commands::media_inheritance_base(&data_dir(), unique_id) {
        let (u, n, a) = (&base.unique_id, &base.name, &base.steam_app_id);
        return resolve_media_for_game_inner(u, n, a, rescan);
    }
    resolve_media_for_game_inner(unique_id, name, steam_app_id, rescan)
}

fn resolve_media_for_game_inner(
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
        // Non-destructive Rescan: clear ONLY negative failure/retry records so
        // providers retry immediately; keep existing positive card/hero sidecars
        // until a valid replacement image actually downloads.
        let artwork_dir = data_dir().join("artwork");
        let stem = crate::artwork_commands::cache_stem(cache_key);
        let hero_dir = artwork_dir.join("hero");
        let _ = std::fs::remove_file(hero_dir.join(format!("{stem}.retry.json")));
        crate::artwork_commands::clear_artwork_fail_record(&artwork_dir, &stem);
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
    let credentials = super::media_credentials::load_media_credentials();
    let online = crate::media_online::load_online_config();
    let developer_keys = crate::media_online::developer_keys_enabled();
    MediaResolver::load(
        MediaPaths::from_dir(data_dir()),
        credentials,
        clock,
        transport,
        &media_sleep,
    )
    .with_online(online, CircuitBreaker::global())
    .with_developer_keys(developer_keys)
}

pub(super) fn media_sleep(millis: i64) {
    if millis > 0 {
        std::thread::sleep(std::time::Duration::from_millis(millis as u64));
    }
}

#[cfg(test)]
#[path = "media_resolve_tests.rs"]
mod tests;
