//! Cards-view artwork: verified portrait downloads cached under
//! `%APPDATA%\RadialLauncher\artwork\`.
//!
//! Priority (the frontend checks the resolver media cache first, so
//! manual Fix Match overrides always win over this command):
//! 1. Official Steam vertical capsule (`library_600x900.jpg`) for a
//!    valid numeric AppID (480 / Spacewar always rejected).
//! 2. SteamGridDB API v2 grids (portrait preferred), only when a key
//!    is configured through the existing DPAPI/env credential store;
//!    the search result must pass the same title-match gate the
//!    resolver uses Ã¢â‚¬â€ ambiguous matches are rejected, never guessed.
//!
//! Every download is size-capped and magic-byte validated before an
//! atomic write; invalid payloads are never cached or served.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

#[path = "artwork_sgdb.rs"]
mod sgdb;

pub(super) fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(5))
            .timeout_read(std::time::Duration::from_secs(15))
            .timeout(std::time::Duration::from_secs(30))
            .build()
    })
}

/// Steam vertical capsule URL for a usable AppID, else None.
/// AppID 480 (Spacewar) is rejected numerically so "0480" cannot slip.
pub(crate) fn steam_capsule_url(app_id: &str) -> Option<String> {
    steam_asset_url(app_id, "library_600x900.jpg")
}

/// Steam header (460x215) URL — keyless fallback when an app has no
/// library capsule (older apps, demos). Verified by download like
/// every other candidate; never assumed to exist.
pub(crate) fn steam_header_url(app_id: &str) -> Option<String> {
    steam_asset_url(app_id, "header.jpg")
}

fn steam_asset_url(app_id: &str, file: &str) -> Option<String> {
    let numeric = app_id.trim().parse::<u64>().ok()?;
    if numeric == 0 || numeric == 480 {
        return None;
    }
    Some(format!(
        "https://cdn.akamai.steamstatic.com/steam/apps/{numeric}/{file}"
    ))
}

#[path = "artwork_failcache.rs"]
mod failcache;
#[path = "artwork_thumb.rs"]
mod thumb;

/// Normalized-derivative path for a verified original, falling
/// back to the original itself when generation is unavailable.
fn card_artwork_path(dir: &Path, stem: &str, original: &Path) -> String {
    thumb::ensure_card_thumbnail(dir, stem, original)
        .unwrap_or_else(|| original.to_path_buf())
        .to_string_lossy()
        .into_owned()
}
#[cfg(test)]
pub(crate) use failcache::set_fail_write_hook_for_test;
#[cfg(test)]
pub(crate) use failcache::{
    artwork_config_revision, clear_artwork_fail_records, now_ms, read_fail_record,
    set_fail_lock_hook_for_test, should_skip_retry, write_fail_record, FailLockEvent,
};
pub(crate) use failcache::{
    capture_credentials_snapshot, clear_artwork_fail_record, clear_artwork_fail_records_locked,
    fail_record_blocks_retry, lock_artwork_config, write_fail_record_guarded,
};

/// Extension for a payload whose magic bytes identify a raster image.
pub(crate) fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 512 {
        return None;
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("jpg");
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some("png");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    None
}

/// Stable cache stem (FNV-1a 64) from canonical identity Ã¢â‚¬â€ never the
/// raw title, so renames/fixes do not orphan or collide caches.
pub(crate) fn cache_stem(identity: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in identity.trim().to_ascii_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn artwork_dir() -> PathBuf {
    crate::launcher_settings::data_dir().join("artwork")
}

fn find_cached(dir: &Path, stem: &str) -> Option<PathBuf> {
    for ext in ["jpg", "png", "webp", "gif"] {
        let candidate = dir.join(format!("{stem}.{ext}"));
        if candidate.is_file() {
            if let Ok(bytes) = std::fs::read(&candidate) {
                if image_extension(&bytes).is_some() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn download(url: &str) -> Option<Vec<u8>> {
    let resp = agent()
        .get(url)
        .set("User-Agent", "RadialLauncher")
        .call()
        .ok()?;
    if resp.status() != 200 {
        return None;
    }
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES || image_extension(&bytes).is_none() {
        return None;
    }
    Some(bytes)
}

fn write_sidecar(dir: &Path, stem: &str, source: &str, url: &str) {
    let fetched_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let meta = serde_json::json!({
        "provider": source,
        "sourceUrl": url,
        "artworkType": "portrait",
        "manual": false,
        "fetchedAtUnix": fetched_at,
    });
    let _ = std::fs::write(dir.join(format!("{stem}.json")), meta.to_string());
}

/// Returns the absolute local path of verified portrait artwork, or
/// an error string when no source produced a valid image (the
/// frontend then keeps its placeholder/icon fallback).
#[tauri::command]
pub async fn get_card_artwork(
    unique_id: String,
    name: String,
    steam_app_id: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let identity = if unique_id.trim().is_empty() {
            name.clone()
        } else {
            unique_id.clone()
        };
        if identity.trim().is_empty() {
            return Err("missing game identity".to_owned());
        }
        let dir = artwork_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = cache_stem(&identity);
        if let Some(cached) = find_cached(&dir, &stem) {
            return Ok(card_artwork_path(&dir, &stem, &cached));
        }

        // Atomic credential/revision snapshot: both are read under
        // the fail-record lock, so the revision always matches the
        // configuration the credentials came from (a credential
        // save holds the same lock across its settings write and
        // invalidation). The lock is released before any network
        // work; only the final guarded write re-acquires it.
        let (credentials, start_revision) = capture_credentials_snapshot();
        let has_sgdb_key = !credentials.steam_grid_db_api_key.trim().is_empty();
        // Negative cache: don't hammer providers for a game whose
        // sources all failed recently under THIS configuration
        // generation (same key configuration + generation match;
        // a stale-generation record never blocks, even if its
        // deletion during invalidation failed).
        if fail_record_blocks_retry(&dir, &stem, start_revision, has_sgdb_key) {
            return Err("no verified artwork available (recently failed)".to_owned());
        }
        let mut attempts: Vec<(&'static str, String)> = Vec::new();
        if let Some(url) = steam_capsule_url(&steam_app_id) {
            attempts.push(("Steam", url));
        }
        if let Some(url) = steam_header_url(&steam_app_id) {
            attempts.push(("Steam", url));
        }
        if has_sgdb_key && !name.trim().is_empty() {
            if let Some(url) = sgdb::sgdb_grid_url(&name, &credentials.steam_grid_db_api_key) {
                attempts.push(("SteamGridDB", url));
            }
        }
        for (source, url) in attempts {
            let Some(bytes) = download(&url) else {
                continue;
            };
            let Some(ext) = image_extension(&bytes) else {
                continue;
            };
            let final_path = dir.join(format!("{stem}.{ext}"));
            static WRITE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let seq = WRITE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let tmp_path = dir.join(format!("{stem}.tmp-{}-{seq}", std::process::id()));
            std::fs::write(&tmp_path, &bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp_path, &final_path).map_err(|e| {
                let _ = std::fs::remove_file(&tmp_path);
                e.to_string()
            })?;
            write_sidecar(&dir, &stem, source, &url);
            // Serialize with guarded writes/invalidations (positive
            // artwork itself is never revision-guarded or removed).
            let _lock = lock_artwork_config();
            let _ = std::fs::remove_file(dir.join(format!("{stem}.fail.json")));
            drop(_lock);
            // Original stays preserved on disk (with its sidecar);
            // cards render the normalized 440×550 derivative.
            return Ok(card_artwork_path(&dir, &stem, &final_path));
        }
        // Guarded: if credentials changed (or this game was
        // manually matched/rescanned) while our attempts ran, the
        // invalidation already happened — don't resurrect the
        // negative entry under the new configuration.
        write_fail_record_guarded(&dir, &stem, has_sgdb_key, start_revision);
        Err("no verified artwork available".to_owned())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
#[path = "artwork_commands_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "artwork_race_tests.rs"]
mod race_tests;
