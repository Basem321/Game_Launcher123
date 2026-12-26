//! One-time matcher-version migration for derived media caches.
//!
//! Non-destructive contract: migration NEVER deletes previously valid artwork,
//! descriptions, or videos for plausible entries. It drops only clearly wrong
//! automatic entries (title mismatch and not exact Steam AppID match) plus
//! non-manual own-launcher entries and stale stored IDs. Explicit user choices
//! (`overrides.json` and `Manual_*`) are untouched.

use crate::cache::{load_media_cache_raw, load_overrides, write_pretty_json, MediaPaths};
use crate::models::MediaResult;
use crate::resolved_ids::ResolvedIds;
use radial_core::naming::titles_match_full;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[path = "migration_rules.rs"]
mod rules;

pub const MATCHER_STATE_FILE: &str = "matcher_state.json";
/// Migration generation in `matcher_state.json` (kept separate from
/// `CURRENT_MATCHER_VERSION` cache entry `lookup_version`). Version 10 removes
/// non-manual wrong-title entries, own-launcher entries, and their stored
/// provider IDs while keeping good `lv=8` entries and all manual choices.
pub const MIGRATION_VERSION: i32 = 10;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MatcherState {
    #[serde(default)]
    matcher_version: i32,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub ran: bool,
    pub dropped_media_cache: usize,
    pub dropped_resolutions: usize,
    pub dropped_resolved_ids: usize,
    pub preserved_keys: HashSet<String>,
    /// Provider match keys (`steam:`/`igdb:`/`sgdb:`) of rejected wrong entries,
    /// used to disassociate non-manual card sidecars without deleting originals.
    pub rejected_match_keys: Vec<String>,
}

pub fn is_manual_key(key: &str) -> bool {
    key.trim().to_ascii_lowercase().starts_with("manual_")
}

/// True only when `previous.title` is compatible with `effective_name` via
/// `titles_match_full`, or `previous.app_id` equals `known_steam_app_id`.
pub fn is_plausible_previous(
    effective_name: &str,
    known_steam_app_id: Option<&str>,
    previous: &MediaResult,
) -> bool {
    let title = previous.title.trim();
    if title.is_empty() || previous.source.eq_ignore_ascii_case("Local") {
        return false;
    }
    if titles_match_full(effective_name.trim(), title, false) {
        return true;
    }
    let known = known_steam_app_id.unwrap_or("").trim();
    !known.is_empty() && known != "480" && previous.app_id.trim() == known
}

pub fn read_matcher_version(data_dir: &Path) -> i32 {
    fs::read_to_string(data_dir.join(MATCHER_STATE_FILE))
        .ok()
        .and_then(|raw| serde_json::from_str::<MatcherState>(&raw).ok())
        .map(|state| state.matcher_version)
        .unwrap_or(0)
}

pub fn write_matcher_version(data_dir: &Path, version: i32) -> std::io::Result<()> {
    write_pretty_json(
        &data_dir.join(MATCHER_STATE_FILE),
        &MatcherState {
            matcher_version: version,
        },
    )
}

fn match_keys_for(entry: &MediaResult) -> Vec<String> {
    [
        ("steam", entry.app_id.trim()),
        ("igdb", entry.igdb_game_id.trim()),
        ("sgdb", entry.steam_grid_db_game_id.trim()),
    ]
    .into_iter()
    .filter(|(_, id)| !id.is_empty())
    .map(|(prefix, id)| format!("{prefix}:{id}"))
    .collect()
}

/// Non-destructively migrate caches once per `MIGRATION_VERSION`:
/// - Drops only non-manual wrong-title / own-launcher entries (keeps `lv=8` good).
/// - Removes non-manual `media_ids.json` entries for dropped wrong keys.
/// - Clears `cache_failures.json` so stale entries can retry cleanly.
/// - Preserves `overrides.json`, `Manual_*`, and their stored IDs verbatim.
pub fn migrate_matcher_caches_once(paths: &MediaPaths) -> MigrationReport {
    let current = read_matcher_version(&paths.data_dir);
    let overrides = load_overrides(&paths.overrides_file);
    let preserved_keys: HashSet<String> = overrides
        .keys()
        .map(|k| k.trim().to_ascii_lowercase())
        .filter(|k| !k.is_empty())
        .collect();
    if current >= MIGRATION_VERSION {
        return MigrationReport {
            ran: false,
            preserved_keys,
            ..Default::default()
        };
    }

    let keep_override = |key: &str| {
        let lower = key.trim().to_ascii_lowercase();
        is_manual_key(&lower) || preserved_keys.contains(&lower)
    };

    let mut dropped_media_cache = 0usize;
    let mut dropped_keys: HashSet<String> = HashSet::new();
    let mut rejected_match_keys: Vec<String> = Vec::new();
    let mut map = load_media_cache_raw(&paths.cache_file);
    if !map.is_empty() {
        let before = map.len();
        let lib_map = rules::library_identity_map(&paths.data_dir);
        map.retain(|k, v| {
            if keep_override(k) {
                return true;
            }
            if rules::cache_key_is_own_launcher(k, &v.title) {
                rejected_match_keys.extend(match_keys_for(v));
                dropped_keys.insert(k.to_ascii_lowercase());
                return false;
            }
            let (eff_name, known_app) = rules::inferred_identity(k, &lib_map);
            // Drop wrong-title entries even at current lookup_version; keep good lv=8.
            let plausible = rules::migration_cache_entry_ok(&eff_name, known_app.as_deref(), v);
            if !plausible {
                rejected_match_keys.extend(match_keys_for(v));
                dropped_keys.insert(k.to_ascii_lowercase());
            }
            plausible
        });
        dropped_media_cache = before - map.len();
        if dropped_media_cache > 0 {
            let _ = write_pretty_json(&paths.cache_file, &map);
        }
        rejected_match_keys.sort();
        rejected_match_keys.dedup();
    }

    let mut resolved_ids = ResolvedIds::load(&paths.resolved_ids_file);
    let mut dropped_resolved_ids = 0usize;
    let mut ids_changed = false;
    for key in resolved_ids.keys() {
        let lower = key.to_ascii_lowercase();
        if keep_override(&key) {
            continue;
        }
        if (dropped_keys.contains(&lower) || rules::cache_key_is_own_launcher(&key, ""))
            && resolved_ids.remove(&key)
        {
            dropped_resolved_ids += 1;
            ids_changed = true;
        }
    }
    if ids_changed {
        let _ = resolved_ids.save(&paths.resolved_ids_file);
    }

    let _ = crate::failure_cache::MediaFailureCache::update_transaction(
        &paths.failure_cache_file,
        |cache| {
            cache.clear_all();
            Ok(())
        },
    );

    let _ = write_matcher_version(&paths.data_dir, MIGRATION_VERSION);

    MigrationReport {
        ran: true,
        dropped_media_cache,
        dropped_resolutions: 0,
        dropped_resolved_ids,
        preserved_keys,
        rejected_match_keys,
    }
}

#[cfg(test)]
#[path = "migration_v10_tests.rs"]
mod v10_tests;
