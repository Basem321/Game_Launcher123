//! One-time re-evaluation of saved companion links and cleanup of inherited
//! card art for links that no longer qualify. Never touches manual art
//! choices or "Not a launcher" opt-outs.

use crate::companion_commands::library_games_in;
use crate::companion_store::{entry_of, load_store, save_store, store_path, CompanionInfo};
use radial_core::models::DetectedGame;
use radial_core::naming::{classify_companion_in_library_with, CompanionEntry};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// Re-evaluate automatically saved `install-folder` links once (persisted
/// store flag `folderLinksRechecked`). Links that no longer qualify are
/// dropped together with their inherited card art; manual art and opt-outs
/// are never touched. Fails safe (does nothing) when the library is absent.
pub(crate) fn recheck_saved_links_once(root: &Path) {
    let _guard = lock();
    let mut store = load_store(root);
    if store.folder_links_rechecked || !store_path(root).exists() {
        return;
    }
    let games = library_games_in(root);
    if games.is_empty() {
        return;
    }
    let entries: Vec<CompanionEntry> = games.iter().map(entry_of).collect();
    let shared = crate::companion_folders::shared_folder_roots();
    let mut dropped = Vec::new();
    let mut next_links = HashMap::new();
    for (uid, info) in &store.links {
        let keep = if info.reason == "install-folder" {
            entries
                .iter()
                .find(|e| e.unique_id.eq_ignore_ascii_case(uid))
                .and_then(|e| classify_companion_in_library_with(e, &entries, shared))
                .map(|m| CompanionInfo {
                    base_unique_id: m.base_unique_id,
                    base_name: m.base_name,
                    base_steam_app_id: m.base_steam_app_id,
                    reason: m.reason.to_owned(),
                    label: info.label.clone(),
                    in_library: true,
                })
        } else {
            Some(info.clone()) // title / online links are unaffected by folder rules
        };
        match keep {
            Some(k) => {
                next_links.insert(uid.clone(), k);
            }
            None => dropped.push(uid.clone()),
        }
    }
    for uid in &dropped {
        drop_inherited_card_art(root, uid, &games);
    }
    store.links = next_links;
    store.folder_links_rechecked = true;
    let _ = save_store(root, &store);
}

/// Drop inherited (non-manual) card art for links that disappeared.
pub(crate) fn drop_stale_link_art(
    root: &Path,
    old_links: &HashMap<String, CompanionInfo>,
    next_links: &HashMap<String, CompanionInfo>,
    games: &[DetectedGame],
) {
    for uid in old_links.keys() {
        if !next_links.keys().any(|k| k.eq_ignore_ascii_case(uid)) {
            drop_inherited_card_art(root, uid, games);
        }
    }
}

fn drop_inherited_card_art(root: &Path, uid: &str, games: &[DetectedGame]) {
    let identity = games
        .iter()
        .find(|g| g.unique_id.eq_ignore_ascii_case(uid))
        .map(|g| {
            if g.unique_id.trim().is_empty() {
                g.name.as_str()
            } else {
                g.unique_id.as_str()
            }
        })
        .unwrap_or(uid);
    let stem = crate::artwork_commands::cache_stem(identity);
    let art_dir = root.join("artwork");
    let Some(sidecar) = crate::artwork_commands::cache::read_sidecar(&art_dir, &stem) else {
        return;
    };
    if sidecar.manual {
        return; // user's explicit choice is never removed
    }
    if sidecar.inherited_from.trim().is_empty() && sidecar.tier != 3 {
        return; // only inherited art belongs to the link
    }
    let _ = std::fs::remove_file(art_dir.join(format!("{stem}.json")));
    let _ = std::fs::remove_file(art_dir.join(format!("{stem}.poster-retry.json")));
    crate::companion_commands::remove_card_thumbs(&art_dir.join("thumbnails"), &stem);
}
