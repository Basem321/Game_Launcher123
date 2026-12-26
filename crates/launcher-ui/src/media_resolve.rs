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
    // Shared settings tx lock first, then artwork config lock across settings
    // write and negative-cache invalidation.
    let _settings_tx = crate::settings_tx::lock_settings_transaction()?;
    let _config_guard = crate::artwork_commands::lock_artwork_config();
    // BUG-090: locked atomic RMW preserves unrelated credentials on error.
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
    // Invalidate negative cache before obsolete legacy cleanup (BUG-089).
    let supplied = !igdb_client_id.trim().is_empty()
        || !igdb_client_secret.trim().is_empty()
        || !steam_grid_db_api_key.trim().is_empty();
    if supplied || clear_igdb || clear_sgdb {
        crate::artwork_commands::clear_artwork_fail_records_locked(&data_dir().join("artwork"));
    }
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
    resolve_shared(unique_id, name, steam_app_id, false)
}

fn resolve_shared(
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
    rescan: bool,
) -> radial_media::models::MediaResult {
    let root = data_dir();
    let cache_key = if unique_id.trim().is_empty() {
        name.trim()
    } else {
        unique_id.trim()
    };
    let flight_key = if rescan {
        format!("rescan:{cache_key}")
    } else {
        cache_key.to_owned()
    };
    crate::media_inflight::coalesce(&flight_key, || {
        let clock = SystemClock;
        let transport = UreqTransport;
        let mut resolver = create_media_resolver(&clock, &transport);
        if rescan {
            resolver.on_rescan_game(unique_id, cache_key);
            let artwork_dir = root.join("artwork");
            let stem = crate::artwork_commands::cache_stem(cache_key);
            let _ =
                std::fs::remove_file(artwork_dir.join("hero").join(format!("{stem}.retry.json")));
            crate::artwork_commands::clear_artwork_fail_record(&artwork_dir, &stem);
            crate::artwork_poster_recheck::mark_full_recheck(&artwork_dir, &stem);
        }
        let app_opt = (!steam_app_id.trim().is_empty()).then_some(steam_app_id.trim());
        let mut media = resolver.resolve(unique_id, name, app_opt);
        if !media.has_image() {
            if let Some(derived) = crate::media_inflight::derived_title_for(&root, unique_id, name)
            {
                let alt = resolver.resolve(unique_id, &derived, app_opt);
                if alt.has_image() || !alt.app_id.is_empty() || !alt.igdb_game_id.is_empty() {
                    media = alt;
                }
            }
        }
        let overrides = radial_media::cache::load_overrides(&root.join("overrides.json"));
        let ov = overrides.get(unique_id.trim());
        let eff = ov
            .map(|e| e.display_name.trim())
            .filter(|t| !t.is_empty())
            .unwrap_or(name.trim());
        let aid = ov
            .map(|e| e.app_id.trim())
            .filter(|id| !id.is_empty())
            .unwrap_or(steam_app_id.trim());
        if !super::media_name_cover::has_usable_art(&media, aid) {
            if let Some(found) = super::media_name_cover::strict_name_keyed_cover(&root, name, eff)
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
    })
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
    let media = resolve_shared(unique_id, name, steam_app_id, rescan);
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
