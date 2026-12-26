//! Atomic per-key cache transactions so concurrent resolvers never clobber
//! each other's saved media, and non-destructive removals never wipe preserved
//! entries of unrelated games (including older `lookup_version` fallbacks).

use super::{load_media_cache_raw, write_pretty_json};
use crate::models::{CachedResolution, MediaResult};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

fn cache_path_lock(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let registry = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut guard = registry.lock().unwrap_or_else(|p| p.into_inner());
    guard
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

/// Atomically merge one entry into `cache.json` under a per-path mutex so
/// concurrent resolves never clobber each other's saved media.
pub fn update_media_cache_entry(path: &Path, key: &str, entry: MediaResult) -> std::io::Result<()> {
    let lock = cache_path_lock(path);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut map = load_media_cache_raw(path);
    map.insert(key.to_owned(), entry);
    write_pretty_json(path, &map)
}

/// Atomically merge one entry into `steam_resolution_cache.json`.
pub fn update_resolution_cache_entry(
    path: &Path,
    key: &str,
    entry: CachedResolution,
) -> std::io::Result<()> {
    let lock = cache_path_lock(path);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut map: HashMap<String, CachedResolution> = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    map.insert(key.to_owned(), entry);
    write_pretty_json(path, &map)
}

/// Remove only the listed keys from `cache.json` under the per-path mutex,
/// leaving every other stored entry (including older `lookup_version` values
/// kept as non-destructive fallback) untouched on disk.
pub fn remove_media_cache_keys(path: &Path, keys: &[String]) -> std::io::Result<()> {
    let lock = cache_path_lock(path);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut map = load_media_cache_raw(path);
    let before = map.len();
    for key in keys {
        map.remove(key);
    }
    if map.len() == before {
        return Ok(());
    }
    write_pretty_json(path, &map)
}

/// Drop only entries that have neither artwork nor video from `cache.json`
/// on disk (BUG-056 credential-change cleanup), leaving every valid entry
/// and its `lookup_version` untouched. Never wipes unrelated preserved media.
pub fn retain_media_cache_art_entries(path: &Path) -> std::io::Result<()> {
    let lock = cache_path_lock(path);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut map = load_media_cache_raw(path);
    let before = map.len();
    map.retain(|_, entry| entry.has_image() || entry.has_video());
    if map.len() == before {
        return Ok(());
    }
    write_pretty_json(path, &map)
}
