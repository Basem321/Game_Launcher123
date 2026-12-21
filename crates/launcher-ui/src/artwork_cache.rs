//! Authoritative card-artwork cache association (BUG-A).
//!
//! The `<stem>.json` sidecar is the ONLY lookup key for a cached
//! original: it records the exact `originalFile` name and the
//! `matchKey` (provider + id) that produced it. Extension scans are
//! gone, so a newly downloaded PNG can never be shadowed by an old
//! JPEG. Originals are content-addressed (`<stem>-<sha16>.<ext>`)
//! and never overwritten or deleted, so a Fix Match download
//! preserves earlier artwork while making it unreachable.
//!
//! A sidecar whose `matchKey` differs from the game's current
//! effective match is invalidated (sidecar removed, originals kept)
//! and resolution continues to the new source. All association
//! reads/writes for one stem are serialized by `stem_lock`, which
//! `save_game_override_sync` also takes before changing overrides —
//! an in-flight old-match download can therefore never resurrect a
//! stale sidecar after Fix Match.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use super::image_extension;

/// Serialize association + generation decisions for one cache stem.
pub(crate) fn stem_lock(stem: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<std::collections::HashMap<String, Arc<Mutex<()>>>>> =
        OnceLock::new();
    let registry = LOCKS.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    let mut guard = registry.lock().unwrap_or_else(|p| p.into_inner());
    guard
        .entry(stem.to_owned())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

#[derive(Debug, Clone)]
pub(crate) struct ArtworkSidecar {
    pub match_key: String,
    pub original_file: String,
    pub version: u64,
    pub source_url: String,
}

fn sidecar_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.json"))
}

/// A sidecar may name a file only (no separators / `..`), and it
/// must exist under `dir`; anything else is treated as corruption.
fn safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && Path::new(name).components().count() == 1
}

fn read_json(dir: &Path, stem: &str) -> Option<serde_json::Value> {
    let raw = std::fs::read_to_string(sidecar_path(dir, stem)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub(crate) fn read_sidecar(dir: &Path, stem: &str) -> Option<ArtworkSidecar> {
    let value = read_json(dir, stem)?;
    let match_key = value.get("matchKey")?.as_str()?.trim().to_owned();
    let original_file = value.get("originalFile")?.as_str()?.trim().to_owned();
    if match_key.is_empty() || !safe_file_name(&original_file) {
        return None;
    }
    let version = value.get("version").and_then(|v| v.as_u64()).unwrap_or(1);
    let source_url = value
        .get("sourceUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    Some(ArtworkSidecar {
        match_key,
        original_file,
        version,
        source_url,
    })
}

/// True when a v1 sidecar cached a wide Steam header or SGDB hero
/// instead of a portrait cover for the current match.
pub(crate) fn is_legacy_landscape_sidecar(dir: &Path, stem: &str, match_key: &str) -> bool {
    let Some(sidecar) = read_sidecar(dir, stem) else {
        return false;
    };
    if sidecar.match_key != match_key || sidecar.version >= 2 {
        return false;
    }
    let lower = sidecar.source_url.to_ascii_lowercase();
    lower.contains("/header.jpg") || lower.contains("/heroes/")
}

fn read_prefix(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

fn write_atomic(destination: &Path, bytes: &[u8]) -> Option<()> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = destination.with_extension(format!("tmp-{}-{seq}", std::process::id()));
    let result = (|| {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, destination)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    Some(())
}

/// Store downloaded bytes as a NEW content-addressed original and
/// return its path plus the exact file name for the sidecar. An
/// older original for the same stem is left untouched.
pub(crate) fn store_original(
    dir: &Path,
    stem: &str,
    bytes: &[u8],
) -> Option<(PathBuf, &'static str)> {
    use sha2::{Digest, Sha256};
    let ext = image_extension(bytes)?;
    let digest = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let file_name = format!("{stem}-{}.{ext}", &digest[..16]);
    let final_path = dir.join(&file_name);
    write_atomic(&final_path, bytes)?;
    Some((final_path, ext))
}

/// Exact-file cache lookup. Returns the sidecar's original only
/// when its match key is current and the file still starts with a
/// supported image signature. A stale/broken sidecar is removed;
/// originals are never deleted here.
pub(crate) fn find_cached(dir: &Path, stem: &str, expected_match_key: &str) -> Option<PathBuf> {
    let Some(sidecar) = read_sidecar(dir, stem) else {
        if sidecar_path(dir, stem).is_file() {
            let _ = std::fs::remove_file(sidecar_path(dir, stem));
        }
        return None;
    };
    if sidecar.match_key != expected_match_key {
        let _ = std::fs::remove_file(sidecar_path(dir, stem));
        return None;
    }
    let candidate = dir.join(&sidecar.original_file);
    let prefix = read_prefix(&candidate, 512)?;
    if image_extension(&prefix).is_none() {
        let _ = std::fs::remove_file(sidecar_path(dir, stem));
        return None;
    }
    Some(candidate)
}

pub(crate) fn invalidate(dir: &Path, stem: &str) {
    let _ = std::fs::remove_file(sidecar_path(dir, stem));
}

/// Persist the association atomically. The original file name is
/// stored verbatim (single component only) so lookups never scan
/// extensions.
#[cfg(test)]
pub(crate) fn write_sidecar(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source: &str,
    url: &str,
    original_file: &str,
) -> Option<()> {
    write_sidecar_sized(dir, stem, match_key, source, url, original_file, 0, 0)
}

/// Same association plus the validated image dimensions (width/height in
/// pixels) so the cache records the verified URL and size.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_sidecar_sized(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source: &str,
    url: &str,
    original_file: &str,
    width: u32,
    height: u32,
) -> Option<()> {
    if match_key.trim().is_empty() || !safe_file_name(original_file) {
        return None;
    }
    let fetched_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let artwork_type = if url.contains("/header.jpg") || url.contains("/heroes/") {
        "landscape"
    } else {
        "portrait"
    };
    let mut meta = serde_json::json!({
        "version": 2,
        "matchKey": match_key.trim(),
        "originalFile": original_file,
        "provider": source,
        "sourceUrl": url,
        "artworkType": artwork_type,
        "manual": false,
        "fetchedAtUnix": fetched_at,
    });
    if width > 0 && height > 0 {
        meta["width"] = serde_json::json!(width);
        meta["height"] = serde_json::json!(height);
    }
    write_atomic(&sidecar_path(dir, stem), meta.to_string().as_bytes())
}

pub(crate) fn override_match_key_in(root: &Path, unique_id: &str) -> Option<String> {
    let path = root.join("overrides.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let parsed: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let entry = parsed.get(unique_id.trim())?;
    if let Some(app_id) = entry.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(format!("steam:{app_id}"));
    }
    let object = entry.as_object()?;
    for (field, prefix) in [
        ("AppId", "steam"),
        ("IgdbGameId", "igdb"),
        ("SteamGridDbGameId", "sgdb"),
    ] {
        if let Some(id) = object
            .get(field)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(format!("{prefix}:{id}"));
        }
    }
    None
}

/// Stable identity of the artwork a game SHOULD have now. Explicit
/// Fix Match wins; otherwise the resolver's matched ids; otherwise
/// the incoming Steam AppID; otherwise the strict title.
pub(crate) fn match_key_for(
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
    media: &radial_media::models::MediaResult,
) -> String {
    if let Some(key) = override_match_key_in(&crate::launcher_settings::data_dir(), unique_id) {
        return key;
    }
    for (prefix, id) in [
        ("steam", media.app_id.trim()),
        ("igdb", media.igdb_game_id.trim()),
        ("sgdb", media.steam_grid_db_game_id.trim()),
        ("steam", steam_app_id.trim()),
    ] {
        if !id.is_empty() {
            return format!("{prefix}:{id}");
        }
    }
    format!("name:{}", super::sgdb::strict_title_key(name))
}

#[cfg(test)]
#[path = "artwork_cache_tests.rs"]
mod tests;
