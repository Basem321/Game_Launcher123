//! Tauri commands and production helpers for companion links.

use crate::companion_store::{
    compute_links_in, link_as_base_ref, unlink_companion_in, BaseRef, CompanionInfo,
};
use radial_core::models::DetectedGame;
use radial_core::naming::strict_title_equal;
use radial_media::models::UreqTransport;
use radial_media::sources::url_encode;
use radial_media::steam_queue::SteamRequestQueue;
use radial_media::time::SystemClock;
use std::collections::HashMap;
use std::path::Path;

pub(crate) fn steam_exact_online_title(query: &str) -> Result<Option<(String, String)>, String> {
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
        url_encode(query)
    );
    let transport = UreqTransport;
    let clock = SystemClock;
    let sleep = |ms: i64| {
        if ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(ms as u64));
        }
    };
    let resp = SteamRequestQueue::global()
        .get(&url, &transport, &clock, &sleep)
        .map_err(|e| e.to_string())?;
    if resp.status == 429 || resp.status >= 500 {
        return Err(format!("Steam search transient HTTP {}", resp.status));
    }
    if resp.status != 200 {
        return Ok(None);
    }
    let root: serde_json::Value =
        serde_json::from_str(&resp.body).map_err(|e| format!("Steam search JSON: {e}"))?;
    let Some(items) = root.get("items").and_then(|v| v.as_array()) else {
        return Ok(None);
    };
    for item in items {
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(app_id) = item.get("id").and_then(|id| {
            id.as_u64()
                .map(|n| n.to_string())
                .or_else(|| id.as_str().map(str::to_owned))
        }) else {
            continue;
        };
        if app_id.parse::<u64>().is_ok_and(|n| n > 0 && n != 480) && strict_title_equal(query, name)
        {
            return Ok(Some((name.to_owned(), app_id)));
        }
    }
    Ok(None)
}

pub(crate) fn library_games_in(root: &Path) -> Vec<DetectedGame> {
    radial_discovery::scan_service::load_library_cache(&root.join("library.json"))
}

pub(crate) fn compute_links_for_root(
    root: &Path,
    games: &[DetectedGame],
    allow_online: bool,
) -> HashMap<String, CompanionInfo> {
    compute_links_in(root, games, allow_online, &steam_exact_online_title)
}

#[tauri::command]
pub async fn get_companions() -> Result<HashMap<String, CompanionInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = crate::launcher_settings::data_dir();
        let games = library_games_in(&root);
        Ok(compute_links_for_root(&root, &games, true))
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn unlink_companion(unique_id: String) -> Result<HashMap<String, CompanionInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = crate::launcher_settings::data_dir();
        let games = library_games_in(&root);
        let uid = unique_id.trim();
        let game = games.iter().find(|g| g.unique_id.eq_ignore_ascii_case(uid));
        unlink_companion_in(&root, uid)?;
        // Drop the inherited sidecar association + derived card thumbnails so
        // the entry rebuilds its own poster from its own identity. Originals stay.
        let identity = match game {
            Some(g) if g.unique_id.trim().is_empty() => g.name.as_str(),
            Some(g) => g.unique_id.as_str(),
            None => uid,
        };
        let stem = crate::artwork_commands::cache_stem(identity);
        let art_dir = root.join("artwork");
        crate::artwork_commands::invalidate_card_artwork_association(&art_dir, &stem);
        crate::artwork_commands::clear_artwork_fail_record(&art_dir, &stem);
        remove_card_thumbs(&art_dir.join("thumbnails"), &stem);
        Ok(compute_links_offline(&root, &games))
    })
    .await
    .map_err(|err| err.to_string())?
}

pub(crate) fn remove_card_thumbs(thumbs_dir: &Path, stem: &str) {
    let prefix = format!("{stem}-card-v");
    if let Ok(entries) = std::fs::read_dir(thumbs_dir) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn compute_links_offline(root: &Path, games: &[DetectedGame]) -> HashMap<String, CompanionInfo> {
    compute_links_in(root, games, false, &|_| Err("offline".to_owned()))
}

/// Effective companion or Demo/Playtest/Beta base link for media inheritance
/// (unless user Fix Match).
pub(crate) fn media_inheritance_base(root: &Path, unique_id: &str) -> Option<BaseRef> {
    if crate::artwork_commands::override_artwork_match_in(root, unique_id).is_some() {
        return None;
    }
    if let Some(link) = link_as_base_ref(root, unique_id) {
        return Some(link);
    }
    let games = library_games_in(root);
    let game = games
        .iter()
        .find(|g| g.unique_id.eq_ignore_ascii_case(unique_id))?;
    crate::companion_store::demo_base_in(
        root,
        &game.unique_id,
        &game.name,
        &games,
        true,
        &steam_exact_online_title,
    )
}
