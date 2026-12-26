//! Permanently stored resolved provider ids per game, so later runs call
//! only `/v1/game/{id}` (and `/v1/sgdb/art/{id}`) instead of searching again.

use crate::cache::write_pretty_json;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ResolvedIdsEntry {
    #[serde(default)]
    pub igdb_game_id: String,
    #[serde(default)]
    pub steam_grid_db_game_id: String,
}

#[derive(Debug, Default)]
pub struct ResolvedIds {
    entries: HashMap<String, ResolvedIdsEntry>,
}

impl ResolvedIds {
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let raw = raw.trim_start_matches('\u{feff}');
        let entries = serde_json::from_str::<HashMap<String, ResolvedIdsEntry>>(raw)
            .unwrap_or_default()
            .into_iter()
            .filter(|(key, _)| !key.trim().is_empty())
            .collect();
        Self { entries }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_pretty_json(path, &self.entries)
    }

    pub fn get(&self, cache_key: &str) -> Option<&ResolvedIdsEntry> {
        self.entries.get(cache_key.trim())
    }

    /// Returns true when the stored IGDB id changed.
    pub fn set_igdb(&mut self, cache_key: &str, igdb_game_id: &str) -> bool {
        let key = cache_key.trim();
        let id = igdb_game_id.trim();
        if key.is_empty() || id.is_empty() {
            return false;
        }
        let entry = self.entries.entry(key.to_owned()).or_default();
        if entry.igdb_game_id == id {
            return false;
        }
        entry.igdb_game_id = id.to_owned();
        true
    }

    /// Returns true when the stored SteamGridDB id changed.
    pub fn set_sgdb(&mut self, cache_key: &str, sgdb_game_id: &str) -> bool {
        let key = cache_key.trim();
        let id = sgdb_game_id.trim();
        if key.is_empty() || id.is_empty() {
            return false;
        }
        let entry = self.entries.entry(key.to_owned()).or_default();
        if entry.steam_grid_db_game_id == id {
            return false;
        }
        entry.steam_grid_db_game_id = id.to_owned();
        true
    }

    pub fn remove(&mut self, cache_key: &str) -> bool {
        self.entries.remove(cache_key.trim()).is_some()
    }

    pub fn clear_igdb(&mut self, cache_key: &str) -> bool {
        let key = cache_key.trim();
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        if entry.igdb_game_id.is_empty() {
            return false;
        }
        entry.igdb_game_id.clear();
        if entry.steam_grid_db_game_id.is_empty() {
            self.entries.remove(key);
        }
        true
    }

    pub fn clear_sgdb(&mut self, cache_key: &str) -> bool {
        let key = cache_key.trim();
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        if entry.steam_grid_db_game_id.is_empty() {
            return false;
        }
        entry.steam_grid_db_game_id.clear();
        if entry.igdb_game_id.is_empty() {
            self.entries.remove(key);
        }
        true
    }

    pub fn keys(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    /// Case-insensitive existence check for exact cache key.
    pub fn contains_key_ci(&self, cache_key: &str) -> bool {
        self.entries
            .keys()
            .any(|k| k.eq_ignore_ascii_case(cache_key.trim()))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_ids_round_trip_and_track_changes() {
        let dir = std::env::temp_dir().join(format!("radial-ids-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("media_ids.json");
        let mut ids = ResolvedIds::load(&path);
        assert!(ids.set_igdb("game-1", "42"));
        assert!(!ids.set_igdb("game-1", "42"));
        assert!(ids.set_sgdb("game-1", "55"));
        assert_eq!(ids.len(), 1);
        ids.save(&path).unwrap();

        let mut loaded = ResolvedIds::load(&path);
        let entry = loaded.get("game-1").unwrap();
        assert_eq!(entry.igdb_game_id, "42");
        assert_eq!(entry.steam_grid_db_game_id, "55");
        assert!(loaded.remove("game-1"));
        assert!(loaded.is_empty());
        assert!(!loaded.set_igdb("", "42"));
        let _ = fs::remove_dir_all(&dir);
    }
}
