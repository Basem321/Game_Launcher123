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

use std::path::{Path, PathBuf};

const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

#[path = "artwork_cache.rs"]
mod cache;
#[path = "artwork_sgdb.rs"]
mod sgdb;

pub(crate) use cache::{
    invalidate as invalidate_card_artwork_association,
    override_match_key_in as override_artwork_match_in, stem_lock as artwork_stem_lock,
};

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
#[path = "artwork_resolve.rs"]
mod resolve;
#[path = "artwork_thumb.rs"]
mod thumb;

pub(crate) use resolve::{safe_download_image_classified, RemoteFailure};

/// Normalized-derivative path for a verified original, falling
/// back to the original itself when generation is unavailable.
/// Derivatives live under `artwork/thumbnails/` inside the
/// asset-protocol scope (see tauri.conf.json).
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

pub(crate) fn artwork_dir() -> PathBuf {
    crate::launcher_settings::data_dir().join("artwork")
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
        resolve::resolve_card_artwork(&dir, &stem, &unique_id, &name, &steam_app_id)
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
