#[path = "media_credentials.rs"]
pub(crate) mod media_credentials;
#[path = "media_dpapi.rs"]
mod media_dpapi;
#[path = "media_legacy_keys.rs"]
mod media_legacy_keys;
#[path = "media_override.rs"]
mod media_override;
#[path = "media_resolve.rs"]
mod media_resolve;
#[path = "media_search.rs"]
mod media_search;
use media_credentials::load_media_credentials;
pub(crate) use media_resolve::resolve_card_media_sync;
use media_resolve::{resolve_media_for_game, save_game_override_sync, set_media_credentials_sync};
use media_search::{search_media_matches_sync, search_steam_matches_sync};

use crate::launcher_settings::data_dir;
use radial_media::models::{HttpTransport, UreqTransport};
use radial_media::sources::igdb::IgdbClientState;
use radial_media::time::SystemClock;
use std::collections::HashMap;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaCredentialStatus {
    igdb_credentials_configured: bool,
    steam_grid_db_key_configured: bool,
    /// BUG-089: a stored DPAPI secret exists but cannot be decrypted
    /// under the current Windows user — surfaced explicitly, not hidden.
    igdb_secret_unprotect_failed: bool,
    steam_grid_db_secret_unprotect_failed: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamSearchHit {
    pub(super) app_id: String,
    pub(super) name: String,
    pub(super) capsule_url: String,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSearchHit {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) capsule_url: String,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaConnectionTest {
    igdb_ok: bool,
    igdb_message: String,
    steam_grid_db_ok: bool,
    steam_grid_db_message: String,
}

#[tauri::command]
pub async fn get_cached_media() -> Result<HashMap<String, serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        std::fs::read_to_string(data_dir().join("Cache").join("cache.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn get_media_credential_status() -> Result<MediaCredentialStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let credentials = load_media_credentials();
        let (igdb_failed, sgdb_failed) = media_credentials::dpapi_unprotect_failures();
        MediaCredentialStatus {
            igdb_credentials_configured: !credentials.igdb_client_id.trim().is_empty()
                && !credentials.igdb_client_secret.trim().is_empty(),
            steam_grid_db_key_configured: !credentials.steam_grid_db_api_key.trim().is_empty(),
            igdb_secret_unprotect_failed: igdb_failed,
            steam_grid_db_secret_unprotect_failed: sgdb_failed,
        }
    })
    .await
    .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn test_media_connections(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
) -> Result<MediaConnectionTest, String> {
    tauri::async_runtime::spawn_blocking(move || {
        test_media_connections_sync(igdb_client_id, igdb_client_secret, steam_grid_db_api_key)
    })
    .await
    .map_err(|err| err.to_string())
}

fn test_media_connections_sync(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
) -> MediaConnectionTest {
    let mut credentials = load_media_credentials();
    if !igdb_client_id.trim().is_empty() {
        credentials.igdb_client_id = igdb_client_id.trim().to_owned();
    }
    if !igdb_client_secret.trim().is_empty() {
        credentials.igdb_client_secret = igdb_client_secret.trim().to_owned();
    }
    if !steam_grid_db_api_key.trim().is_empty() {
        credentials.steam_grid_db_api_key = steam_grid_db_api_key.trim().to_owned();
    }

    let igdb_id = credentials.igdb_client_id;
    let igdb_secret = credentials.igdb_client_secret;
    let sgdb_key = credentials.steam_grid_db_api_key;
    let igdb_thread = std::thread::spawn(move || test_igdb_connection(&igdb_id, &igdb_secret));
    let sgdb_thread = std::thread::spawn(move || test_sgdb_connection(&sgdb_key));
    let (igdb_ok, igdb_message) = igdb_thread
        .join()
        .unwrap_or_else(|_| (false, "network error".to_owned()));
    let (steam_grid_db_ok, steam_grid_db_message) = sgdb_thread
        .join()
        .unwrap_or_else(|_| (false, "network error".to_owned()));
    MediaConnectionTest {
        igdb_ok,
        igdb_message,
        steam_grid_db_ok,
        steam_grid_db_message,
    }
}

fn test_igdb_connection(client_id: &str, client_secret: &str) -> (bool, String) {
    if client_id.trim().is_empty() || client_secret.trim().is_empty() {
        return (false, "missing key".to_owned());
    }
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut state = IgdbClientState::default();
    let token = match state.ensure_token(client_id, client_secret, &clock, &transport) {
        Ok(token) => token,
        Err((kind, _)) => return (false, media_failure_label(kind)),
    };
    let delay = |millis: i64| {
        if millis > 0 {
            std::thread::sleep(std::time::Duration::from_millis(millis as u64));
        }
    };
    let response = match state.post_with_rate_limit(
        "https://api.igdb.com/v4/games",
        "fields id; limit 1;",
        client_id,
        &token,
        &clock,
        &delay,
        &transport,
    ) {
        Ok(response) => response,
        Err((kind, _)) => return (false, media_failure_label(kind)),
    };
    if response.status < 400 {
        (true, "OK".to_owned())
    } else {
        (false, media_status_label(response.status))
    }
}

fn test_sgdb_connection(api_key: &str) -> (bool, String) {
    if api_key.trim().is_empty() {
        return (false, "missing key".to_owned());
    }
    let authorization = format!("Bearer {}", api_key.trim());
    // NOTE: SteamGridDB API v2 has no `/me` endpoint (it 404s for
    // every key, valid or not — verified live). Autocomplete is a
    // real, cheap authenticated endpoint: 200 = key works,
    // 401 = key rejected. (Live check without a key: /me -> 404,
    // /search/autocomplete/hades -> 401.)
    let response = UreqTransport.get(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/hades",
        &[("Authorization", authorization.as_str())],
    );
    match response {
        Ok(response) if response.status < 400 => (true, "OK".to_owned()),
        Ok(response) => (false, media_status_label(response.status)),
        Err(_) => (false, "network error".to_owned()),
    }
}

pub(super) fn media_status_label(status: u16) -> String {
    match status {
        400 => "invalid key (400)".to_owned(),
        401 => "invalid key (401)".to_owned(),
        403 => "invalid key (403)".to_owned(),
        429 => "rate limited (429)".to_owned(),
        _ => format!("HTTP {status}"),
    }
}

pub(super) fn media_failure_label(kind: radial_media::failure_cache::MediaFailureKind) -> String {
    match kind {
        radial_media::failure_cache::MediaFailureKind::InvalidKey => "invalid key".to_owned(),
        radial_media::failure_cache::MediaFailureKind::RateLimited => {
            "rate limited (429)".to_owned()
        }
        radial_media::failure_cache::MediaFailureKind::Network => "network error".to_owned(),
        radial_media::failure_cache::MediaFailureKind::NotFound => "no results".to_owned(),
        radial_media::failure_cache::MediaFailureKind::NotAGame => "no results".to_owned(),
    }
}

#[tauri::command]
pub async fn set_media_credentials(
    igdb_client_id: String,
    igdb_client_secret: String,
    steam_grid_db_api_key: String,
    clear_igdb: bool,
    clear_sgdb: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        set_media_credentials_sync(
            igdb_client_id,
            igdb_client_secret,
            steam_grid_db_api_key,
            clear_igdb,
            clear_sgdb,
        )
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn search_steam_matches(query: String) -> Result<Vec<SteamSearchHit>, String> {
    tauri::async_runtime::spawn_blocking(move || search_steam_matches_sync(query))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn search_media_matches(
    query: String,
    provider: String,
) -> Result<Vec<MediaSearchHit>, String> {
    tauri::async_runtime::spawn_blocking(move || search_media_matches_sync(query, provider))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn resolve_game_media(
    unique_id: String,
    name: String,
    steam_app_id: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        resolve_media_for_game(&unique_id, &name, &steam_app_id, false)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn rescan_game_media(
    unique_id: String,
    name: String,
    steam_app_id: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        resolve_media_for_game(&unique_id, &name, &steam_app_id, true)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn save_game_override(
    unique_id: String,
    title: String,
    provider: String,
    match_id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        save_game_override_sync(unique_id, title, provider, match_id)
    })
    .await
    .map_err(|err| err.to_string())?
}
