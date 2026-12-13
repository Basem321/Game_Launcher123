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

/// Negative-cache TTL: a game whose every artwork source failed is
/// not retried against the network for 24h (per-session frontend
/// dedup already covers in-session repeats). A change in key
/// availability (user adds/removes the optional SGDB key) voids
/// the record immediately.
const FAIL_TTL_MS: u64 = 24 * 3600 * 1000;

pub(crate) fn should_skip_retry(
    failed_at_ms: u64,
    had_sgdb_key_then: bool,
    has_sgdb_key_now: bool,
    now_ms: u64,
) -> bool {
    failed_at_ms > 0
        && now_ms >= failed_at_ms
        && now_ms - failed_at_ms < FAIL_TTL_MS
        && had_sgdb_key_then == has_sgdb_key_now
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn read_fail_record(dir: &Path, stem: &str) -> Option<(u64, bool)> {
    let raw = std::fs::read_to_string(dir.join(format!("{stem}.fail.json"))).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    Some((
        value.get("atMs")?.as_u64()?,
        value.get("hadSgdbKey")?.as_bool()?,
    ))
}

/// Delete every artwork negative-cache record in `dir`. Called
/// when provider credentials are saved/changed/cleared and on
/// manual Fix Match / media rescan, so a corrected key (invalid →
/// valid, valid → different valid, or removed) retries artwork
/// immediately instead of waiting out the 24h TTL. Positive
/// artwork files and sidecars are NOT touched. Returns the number
/// of records removed.
/// Provider-configuration revision, bumped whenever negative
/// records are invalidated (credential save/clear, Fix Match,
/// Rescan Media). In-flight artwork requests capture it at start
/// and refuse to write a failure record if it changed meanwhile,
/// so stale work started under old credentials cannot reintroduce
/// a negative entry the newer configuration just invalidated.
/// This is a plain counter — it never derives from secret material.
static CONFIG_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn artwork_config_revision() -> u64 {
    CONFIG_REVISION.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn bump_artwork_config_revision() {
    CONFIG_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// Write a negative record only if the configuration revision is
/// still the one the (possibly slow) request started under.
/// Returns whether the record was written.
pub(crate) fn write_fail_record_guarded(
    dir: &Path,
    stem: &str,
    had_sgdb_key: bool,
    start_revision: u64,
) -> bool {
    if artwork_config_revision() != start_revision {
        return false;
    }
    write_fail_record(dir, stem, had_sgdb_key);
    true
}

pub(crate) fn clear_artwork_fail_records(dir: &Path) -> usize {
    bump_artwork_config_revision();
    let mut removed = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".fail.json") && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// Clear one game's negative record (Fix Match / Rescan Media).
pub(crate) fn clear_artwork_fail_record(dir: &Path, stem: &str) {
    bump_artwork_config_revision();
    let _ = std::fs::remove_file(dir.join(format!("{stem}.fail.json")));
}

fn write_fail_record(dir: &Path, stem: &str, had_sgdb_key: bool) {
    let record = serde_json::json!({
        "atMs": now_ms(),
        "hadSgdbKey": had_sgdb_key,
    });
    let _ = std::fs::write(dir.join(format!("{stem}.fail.json")), record.to_string());
}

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
            return Ok(cached.to_string_lossy().into_owned());
        }

        let credentials = crate::media_commands::media_credentials::load_media_credentials();
        let has_sgdb_key = !credentials.steam_grid_db_api_key.trim().is_empty();
        let start_revision = artwork_config_revision();
        // Negative cache: don't hammer providers for a game whose
        // sources all failed recently (same key configuration).
        if let Some((failed_at, had_key)) = read_fail_record(&dir, &stem) {
            if should_skip_retry(failed_at, had_key, has_sgdb_key, now_ms()) {
                return Err("no verified artwork available (recently failed)".to_owned());
            }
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
            let _ = std::fs::remove_file(dir.join(format!("{stem}.fail.json")));
            return Ok(final_path.to_string_lossy().into_owned());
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
