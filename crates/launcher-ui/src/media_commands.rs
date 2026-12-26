#[path = "media_credentials.rs"]
pub(crate) mod media_credentials;
#[path = "media_legacy_keys.rs"]
mod media_legacy_keys;
#[path = "media_name_cover.rs"]
mod media_name_cover;
#[path = "media_override.rs"]
mod media_override;
#[path = "media_resolve.rs"]
mod media_resolve;
#[path = "media_search.rs"]
mod media_search;
pub(crate) use media_resolve::{resolve_card_media_sync, resolve_own_card_media_sync};
use media_resolve::{resolve_media_for_game, save_game_override_sync};
use media_search::{search_media_matches_sync, search_steam_matches_sync};

use crate::launcher_settings::data_dir;
use std::collections::HashMap;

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

#[tauri::command]
pub async fn get_cached_media() -> Result<HashMap<String, serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = data_dir();
        let mut map: HashMap<String, serde_json::Value> =
            std::fs::read_to_string(root.join("Cache").join("cache.json"))
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_default();
        enrich_companion_cache(&root, &mut map);
        Ok(map)
    })
    .await
    .map_err(|err| err.to_string())?
}

fn enrich_companion_cache(root: &std::path::Path, map: &mut HashMap<String, serde_json::Value>) {
    let games = crate::companion_commands::library_games_in(root);
    let links = crate::companion_store::compute_links_offline_in(root, &games);
    for (uid, link) in links {
        if crate::artwork_commands::override_artwork_match_in(root, &uid).is_some() {
            continue;
        }
        let base_entry = map
            .get(&link.base_unique_id)
            .or_else(|| map.get(&link.base_name))
            .cloned();
        if let Some(entry) = base_entry.filter(|v| v.is_object()) {
            map.insert(uid, entry);
        }
    }
    // Also propagate strict full-title Demo/Playtest/Beta base media (e.g. for preview).
    for g in &games {
        let uid = g.unique_id.trim();
        if uid.is_empty()
            || map.contains_key(uid)
            || crate::artwork_commands::override_artwork_match_in(root, uid).is_some()
        {
            continue;
        }
        if let Some(base) =
            crate::companion_store::demo_base_in(root, uid, &g.name, &games, false, &|_| {
                Err("offline".to_owned())
            })
        {
            let base_entry = map
                .get(&base.unique_id)
                .or_else(|| map.get(&base.name))
                .cloned();
            if let Some(entry) = base_entry.filter(|v| v.is_object()) {
                map.insert(uid.to_owned(), entry);
            }
        }
    }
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
