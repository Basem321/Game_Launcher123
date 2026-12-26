//! Strict base lookup helpers for Demo/Playtest/Beta tier-3 art inheritance.

use crate::companion_store::{load_store, save_store, OnlineCacheEntry, OnlineExactLookup};
use radial_core::models::DetectedGame;
use radial_core::naming::{demo_base_candidate_title, strict_title_equal};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseRef {
    pub unique_id: String,
    pub name: String,
    pub steam_app_id: String,
    pub in_library: bool,
}

fn valid_steam_id(id: &str) -> bool {
    id.parse::<u64>().is_ok_and(|n| n > 0 && n != 480)
}

fn online_base_ref(entry: &OnlineCacheEntry) -> Option<BaseRef> {
    if entry.found && valid_steam_id(&entry.base_steam_app_id) {
        Some(BaseRef {
            unique_id: format!("Steam_{}", entry.base_steam_app_id),
            name: entry.base_name.clone(),
            steam_app_id: entry.base_steam_app_id.clone(),
            in_library: false,
        })
    } else {
        None
    }
}

/// Base for Demo / Playtest / Beta: `name` minus the trailing Demo/Playtest/Beta
/// tag must strictly equal the base game's full title (`strict_title_equal`).
/// Library first, then exact full-title online match. Never a fuzzy match.
pub fn demo_base_in(
    root: &Path,
    uid: &str,
    name: &str,
    games: &[DetectedGame],
    allow_online: bool,
    online: &OnlineExactLookup<'_>,
) -> Option<BaseRef> {
    let base_title = demo_base_candidate_title(name)?;
    if let Some(base) = games.iter().find(|g| {
        !g.unique_id.eq_ignore_ascii_case(uid) && strict_title_equal(&g.name, &base_title)
    }) {
        return Some(BaseRef {
            unique_id: base.unique_id.clone(),
            name: base.name.clone(),
            steam_app_id: base.steam_app_id.clone(),
            in_library: true,
        });
    }
    let mut store = load_store(root);
    if let Some(hit) = store.demo_bases.get(uid) {
        if strict_title_equal(&hit.query, &base_title) {
            return online_base_ref(hit);
        }
    }
    if !allow_online {
        return None;
    }
    match online(&base_title) {
        Ok(Some((title, app_id)))
            if strict_title_equal(&title, &base_title) && valid_steam_id(&app_id) =>
        {
            store.demo_bases.insert(
                uid.to_owned(),
                OnlineCacheEntry {
                    query: base_title,
                    found: true,
                    base_name: title.clone(),
                    base_steam_app_id: app_id.clone(),
                },
            );
            let _ = save_store(root, &store);
            Some(BaseRef {
                unique_id: format!("Steam_{app_id}"),
                name: title,
                steam_app_id: app_id,
                in_library: false,
            })
        }
        Ok(_) => {
            store.demo_bases.insert(
                uid.to_owned(),
                OnlineCacheEntry {
                    query: base_title,
                    found: false,
                    base_name: String::new(),
                    base_steam_app_id: String::new(),
                },
            );
            let _ = save_store(root, &store);
            None
        }
        Err(_) => None,
    }
}

pub fn link_as_base_ref(root: &Path, uid: &str) -> Option<BaseRef> {
    let link = crate::companion_store::lookup_link_in(root, uid)?;
    Some(BaseRef {
        unique_id: link.base_unique_id,
        name: link.base_name,
        steam_app_id: link.base_steam_app_id,
        in_library: link.in_library,
    })
}
