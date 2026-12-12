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
//!    resolver uses â€” ambiguous matches are rejected, never guessed.
//!
//! Every download is size-capped and magic-byte validated before an
//! atomic write; invalid payloads are never cached or served.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

fn agent() -> &'static ureq::Agent {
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
    let numeric = app_id.trim().parse::<u64>().ok()?;
    if numeric == 0 || numeric == 480 {
        return None;
    }
    Some(format!(
        "https://cdn.akamai.steamstatic.com/steam/apps/{numeric}/library_600x900.jpg"
    ))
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

/// Stable cache stem (FNV-1a 64) from canonical identity â€” never the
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

fn response_json(resp: ureq::Response) -> Option<serde_json::Value> {
    let mut text = String::new();
    resp.into_reader()
        .take(2 * 1024 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    serde_json::from_str(&text).ok()
}

fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Pick the best SteamGridDB grid: portrait near 2:3 first, then the
/// largest area; score (community rating) only breaks near-ties.
pub(crate) fn select_grid_url(candidates: &[(String, i64, i64, f64)]) -> Option<String> {
    let portrait_ratio = |w: i64, h: i64| -> f64 {
        if w <= 0 || h <= 0 || h <= w {
            return f64::MAX;
        }
        ((2.0 / 3.0) - (w as f64 / h as f64)).abs()
    };
    candidates
        .iter()
        .filter(|(_, w, h, _)| *h > *w && *w >= 200 && *h >= 300)
        .max_by(|a, b| {
            portrait_ratio(b.1, b.2)
                .total_cmp(&portrait_ratio(a.1, a.2))
                .then_with(|| {
                    (a.1 * a.2)
                        .cmp(&(b.1 * b.2))
                        .then_with(|| a.3.total_cmp(&b.3))
                })
        })
        .map(|(url, _, _, _)| url.clone())
}

fn sgdb_grid_url(title: &str, api_key: &str) -> Option<String> {
    let auth = format!("Bearer {}", api_key.trim());
    let search_url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        url_encode(title)
    );
    let resp = agent()
        .get(&search_url)
        .set("Authorization", &auth)
        .call()
        .ok()?;
    if resp.status() != 200 {
        return None;
    }
    let body = response_json(resp)?;
    let results = body.get("data")?.as_array()?;
    // Identity gate: only an unambiguous normalized-title match earns
    // a grids request. Similar-but-different titles are rejected.
    let matched = results.iter().find(|item| {
        item.get("name")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|name| {
                radial_core::naming::NameNormalizer::normalize(name)
                    == radial_core::naming::NameNormalizer::normalize(title)
                    || radial_core::naming::NameNormalizer::are_same_game(title, name)
            })
    })?;
    let game_id = matched.get("id")?.as_u64()?;
    let grids_url = format!("https://www.steamgriddb.com/api/v2/grids/game/{game_id}");
    let resp = agent()
        .get(&grids_url)
        .set("Authorization", &auth)
        .call()
        .ok()?;
    if resp.status() != 200 {
        return None;
    }
    let body = response_json(resp)?;
    let data = body.get("data")?.as_array()?;
    let candidates: Vec<(String, i64, i64, f64)> = data
        .iter()
        .filter_map(|item| {
            Some((
                item.get("url")?.as_str()?.to_owned(),
                item.get("width")?.as_i64()?,
                item.get("height")?.as_i64()?,
                item.get("score")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0),
            ))
        })
        .collect();
    select_grid_url(&candidates)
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

        let mut attempts: Vec<(&'static str, String)> = Vec::new();
        if let Some(url) = steam_capsule_url(&steam_app_id) {
            attempts.push(("Steam", url));
        }
        let credentials = crate::media_commands::media_credentials::load_media_credentials();
        if !credentials.steam_grid_db_api_key.trim().is_empty() && !name.trim().is_empty() {
            if let Some(url) = sgdb_grid_url(&name, &credentials.steam_grid_db_api_key) {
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
            let tmp_path = dir.join(format!("{stem}.tmp-{}", std::process::id()));
            std::fs::write(&tmp_path, &bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp_path, &final_path).map_err(|e| {
                let _ = std::fs::remove_file(&tmp_path);
                e.to_string()
            })?;
            write_sidecar(&dir, &stem, source, &url);
            return Ok(final_path.to_string_lossy().into_owned());
        }
        Err("no verified artwork available".to_owned())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
#[path = "artwork_commands_tests.rs"]
mod tests;
