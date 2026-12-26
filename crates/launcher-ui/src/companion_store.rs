//! Companion launcher classification store (`companions.json`).
//!
//! Persists links, user opt-outs ("Not a launcher") and exact-online base
//! lookup results so links and opt-outs survive rescans and offline runs.
//! Network lookup is injected so every test runs without network.

use radial_core::models::DetectedGame;
use radial_core::naming::{
    classify_companion_in_library_with, online_base_candidates, strict_title_equal, CompanionEntry,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub use crate::companion_base_lookup::{demo_base_in, link_as_base_ref, BaseRef};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionInfo {
    pub base_unique_id: String,
    pub base_name: String,
    pub base_steam_app_id: String,
    pub reason: String,
    pub label: String,
    pub in_library: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OnlineCacheEntry {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub found: bool,
    #[serde(default)]
    pub base_name: String,
    #[serde(default)]
    pub base_steam_app_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionStoreFile {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub opt_outs: Vec<String>,
    #[serde(default)]
    pub links: HashMap<String, CompanionInfo>,
    #[serde(default)]
    pub online_checked: HashMap<String, OnlineCacheEntry>,
    #[serde(default)]
    pub demo_bases: HashMap<String, OnlineCacheEntry>,
    #[serde(default)]
    pub folder_links_rechecked: bool,
}

/// `Ok(Some((title, app_id)))` = exact match; `Ok(None)` = definitive miss
/// (cacheable); `Err(_)` = transient network error (never cached).
pub type OnlineExactLookup<'a> = dyn Fn(&str) -> Result<Option<(String, String)>, String> + 'a;

pub fn store_path(root: &Path) -> std::path::PathBuf {
    root.join("companions.json")
}

pub fn load_store(root: &Path) -> CompanionStoreFile {
    std::fs::read_to_string(store_path(root))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| CompanionStoreFile {
            schema: 1,
            ..Default::default()
        })
}

pub fn save_store(root: &Path, store: &CompanionStoreFile) -> Result<(), String> {
    crate::json_store::store_json_value(&store_path(root), store)
}

pub fn entry_of(g: &DetectedGame) -> CompanionEntry {
    CompanionEntry {
        unique_id: g.unique_id.clone(),
        name: g.name.clone(),
        steam_app_id: g.steam_app_id.clone(),
        install_dir: g.install_dir.clone(),
        exe_path: g.exe_path.clone(),
        launch_target: g.launch_target.clone(),
    }
}

pub fn has_own_app_id(g: &DetectedGame) -> bool {
    let id = g.steam_app_id.trim();
    !id.is_empty() && id != "480"
}

pub fn valid_steam_id(id: &str) -> bool {
    id.parse::<u64>().is_ok_and(|n| n > 0 && n != 480)
}

pub fn online_companion_info(title: String, app_id: String) -> CompanionInfo {
    CompanionInfo {
        base_unique_id: format!("Steam_{app_id}"),
        base_name: title,
        base_steam_app_id: app_id,
        reason: "online-title".to_owned(),
        label: "Launcher".to_owned(),
        in_library: false,
    }
}

/// Compute companion links for `games`. Library base first, then exact
/// full-title online match; opt-outs always win and survive rescans.
pub fn compute_links_in(
    root: &Path,
    games: &[DetectedGame],
    allow_online: bool,
    online: &OnlineExactLookup<'_>,
) -> HashMap<String, CompanionInfo> {
    let mut store = load_store(root);
    if store.schema == 0 {
        store.schema = 1;
    }
    let opt_outs: HashSet<String> = store
        .opt_outs
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let entries: Vec<CompanionEntry> = games.iter().map(entry_of).collect();
    let shared = crate::companion_folders::shared_folder_roots();
    let mut next_links: HashMap<String, CompanionInfo> = HashMap::new();
    let mut dirty = false;

    for (idx, g) in games.iter().enumerate() {
        let uid = g.unique_id.trim();
        if uid.is_empty() || opt_outs.contains(&uid.to_ascii_lowercase()) || has_own_app_id(g) {
            continue;
        }
        if let Some(found) = classify_companion_in_library_with(&entries[idx], &entries, shared) {
            next_links.insert(
                uid.to_owned(),
                CompanionInfo {
                    base_unique_id: found.base_unique_id,
                    base_name: found.base_name,
                    base_steam_app_id: found.base_steam_app_id,
                    reason: found.reason.to_owned(),
                    label: "Launcher".to_owned(),
                    in_library: true,
                },
            );
            continue;
        }
        for cand in online_base_candidates(&g.name).into_iter().take(3) {
            let key = format!("{}::{}", uid, cand.to_ascii_lowercase());
            if let Some(hit) = store.online_checked.get(&key).cloned() {
                if hit.found && valid_steam_id(&hit.base_steam_app_id) {
                    next_links.insert(
                        uid.to_owned(),
                        online_companion_info(hit.base_name, hit.base_steam_app_id),
                    );
                    break;
                }
                continue;
            }
            if !allow_online {
                break;
            }
            match online(&cand) {
                Ok(Some((title, app_id)))
                    if strict_title_equal(&cand, &title) && valid_steam_id(&app_id) =>
                {
                    store.online_checked.insert(
                        key,
                        OnlineCacheEntry {
                            query: cand.clone(),
                            found: true,
                            base_name: title.clone(),
                            base_steam_app_id: app_id.clone(),
                        },
                    );
                    dirty = true;
                    next_links.insert(uid.to_owned(), online_companion_info(title, app_id));
                    break;
                }
                Ok(_) => {
                    store.online_checked.insert(
                        key,
                        OnlineCacheEntry {
                            query: cand.clone(),
                            found: false,
                            base_name: String::new(),
                            base_steam_app_id: String::new(),
                        },
                    );
                    dirty = true;
                }
                Err(_) => break,
            }
        }
    }
    if dirty || store.links != next_links {
        crate::companion_relink::drop_stale_link_art(root, &store.links, &next_links, games);
        store.links = next_links.clone();
        let _ = save_store(root, &store);
    }
    next_links
}

pub fn compute_links_offline_in(
    root: &Path,
    games: &[DetectedGame],
) -> HashMap<String, CompanionInfo> {
    compute_links_in(root, games, false, &|_| {
        Err("online lookup disabled".to_owned())
    })
}

pub fn lookup_link_in(root: &Path, unique_id: &str) -> Option<CompanionInfo> {
    let uid = unique_id.trim();
    if uid.is_empty() {
        return None;
    }
    crate::companion_relink::recheck_saved_links_once(root);
    let store = load_store(root);
    if store.opt_outs.iter().any(|id| id.eq_ignore_ascii_case(uid)) {
        return None;
    }
    store.links.get(uid).cloned().or_else(|| {
        store
            .links
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(uid))
            .map(|(_, v)| v.clone())
    })
}

/// "Not a launcher": remove link and persist opt-out so rescans never re-link it.
pub fn unlink_companion_in(root: &Path, unique_id: &str) -> Result<(), String> {
    let uid = unique_id.trim();
    if uid.is_empty() {
        return Err("game id is empty".to_owned());
    }
    let mut store = load_store(root);
    if !store.opt_outs.iter().any(|id| id.eq_ignore_ascii_case(uid)) {
        store.opt_outs.push(uid.to_owned());
    }
    store.links.retain(|k, _| !k.eq_ignore_ascii_case(uid));
    let prefix = format!("{}::", uid.to_ascii_lowercase());
    store
        .online_checked
        .retain(|k, _| !k.to_ascii_lowercase().starts_with(&prefix));
    store.demo_bases.retain(|k, _| !k.eq_ignore_ascii_case(uid));
    save_store(root, &store)
}

#[cfg(test)]
#[path = "companion_relink_tests.rs"]
mod relink_tests;
#[cfg(test)]
#[path = "companion_store_tests.rs"]
mod tests;
