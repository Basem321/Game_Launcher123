//! Keyless wide hero artwork cache with backoff-aware retry.
//!
//! Cache layout under `artwork/hero/`: `<stem>.<ext>` (validated wide
//! original), `<stem>.json` (provenance: source, query-stripped URL,
//! dimensions), `<stem>.retry.json` (attempts, next retry time, failure
//! kind). 429/network failures retry after 2/5/15 min (cap 1h) and honor
//! `Retry-After`; only a definitive 404 may be remembered for 24h.

use crate::artwork_ladder::{parse_store_media, pick_first_wide, steam_cdn_url, steam_wide_ladder};
use crate::artwork_queue::{is_backing_off, next_retry_at_ms, RetryKind};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const STORE_URL: &str = "https://store.steampowered.com/api/appdetails";
const MAX_STORE_BYTES: u64 = 1024 * 1024;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn hero_dir(dir: &Path) -> PathBuf {
    dir.join("hero")
}

fn redacted_url(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(mut parsed) => {
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => raw.split(['?', '#']).next().unwrap_or(raw).to_owned(),
    }
}

fn cached_hero(dir: &Path, stem: &str) -> Option<PathBuf> {
    let raw = std::fs::read_to_string(hero_dir(dir).join(format!("{stem}.json"))).ok()?;
    let meta: Value = serde_json::from_str(&raw).ok()?;
    let file_name = meta.get("file")?.as_str()?;
    if file_name.contains(['/', '\\', ':']) || file_name.contains("..") {
        return None;
    }
    let path = hero_dir(dir).join(file_name);
    let bytes = std::fs::read(&path).ok()?;
    crate::artwork_ladder::validate_wide_bytes(&bytes).ok()?;
    Some(path)
}

#[derive(Debug, Clone, Copy)]
struct RetryState {
    attempts: u32,
    next_at_ms: u64,
}

fn read_retry(dir: &Path, stem: &str) -> Option<RetryState> {
    let raw = std::fs::read_to_string(hero_dir(dir).join(format!("{stem}.retry.json"))).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    Some(RetryState {
        attempts: value.get("attempts")?.as_u64()? as u32,
        next_at_ms: value.get("nextAtMs")?.as_u64()?,
    })
}

fn write_retry(dir: &Path, stem: &str, attempts: u32, next_at_ms: u64, kind: RetryKind) {
    let record = json!({
        "attempts": attempts,
        "nextAtMs": next_at_ms,
        "kind": kind.label(),
        "longCache": kind.long_cache_allowed(),
    });
    let _ = std::fs::write(
        hero_dir(dir).join(format!("{stem}.retry.json")),
        record.to_string(),
    );
}

fn clear_retry(dir: &Path, stem: &str) {
    let _ = std::fs::remove_file(hero_dir(dir).join(format!("{stem}.retry.json")));
}

/// Core resolution with injected store/image fetchers (tests use mocks;
/// production passes the real HTTPS fetchers below).
pub(crate) fn resolve_hero_artwork_with(
    dir: &Path,
    stem: &str,
    app_id: &str,
    fetch_store: &dyn Fn(&str) -> Option<String>,
    fetch_image: &mut dyn FnMut(&str) -> crate::artwork_ladder::FetchResult,
    now_ms: u64,
) -> Result<String, String> {
    let hero = hero_dir(dir);
    std::fs::create_dir_all(&hero).map_err(|e| format!("hero cache dir failed: {e}"))?;
    if let Some(path) = cached_hero(dir, stem) {
        return Ok(path.to_string_lossy().into_owned());
    }
    if let Some(state) = read_retry(dir, stem) {
        if is_backing_off(state.next_at_ms, now_ms) {
            let wait_s = (state.next_at_ms - now_ms).div_ceil(1000);
            return Err(format!(
                "wide hero artwork is backing off after a recent failure (retry in {wait_s}s)"
            ));
        }
    }
    if steam_cdn_url(app_id, "header.jpg").is_none() {
        return Err("no verified Steam AppID for wide hero artwork".into());
    }
    let store = fetch_store(app_id)
        .map(|raw| parse_store_media(&raw))
        .unwrap_or_default();
    let ladder = steam_wide_ladder(app_id, &store);
    if ladder.is_empty() {
        return Err("no verified Steam AppID for wide hero artwork".into());
    }
    match pick_first_wide(&ladder, fetch_image) {
        Ok((source, url, bytes, dims)) => {
            let ext = crate::artwork_commands::image_extension(&bytes).unwrap_or("jpg");
            let file_name = format!("{stem}.{ext}");
            let tmp = hero.join(format!(".{stem}.tmp-{}", std::process::id()));
            std::fs::write(&tmp, &bytes).map_err(|e| format!("hero cache write failed: {e}"))?;
            let final_path = hero.join(&file_name);
            std::fs::rename(&tmp, &final_path)
                .map_err(|e| format!("hero cache rename failed: {e}"))?;
            let meta = json!({
                "file": file_name,
                "source": source,
                "url": redacted_url(&url),
                "logoUrl": crate::artwork_ladder::steam_logo_url(app_id),
                "width": dims.0,
                "height": dims.1,
                "atMs": now_ms,
            });
            let _ = std::fs::write(hero.join(format!("{stem}.json")), meta.to_string());
            clear_retry(dir, stem);
            Ok(final_path.to_string_lossy().into_owned())
        }
        Err((kind, retry_after)) => {
            let attempts = read_retry(dir, stem)
                .map(|state| state.attempts.saturating_add(1))
                .unwrap_or(1);
            let next_at = next_retry_at_ms(now_ms, attempts, kind, retry_after.as_deref());
            write_retry(dir, stem, attempts, next_at, kind);
            let wait_s = (next_at - now_ms).div_ceil(1000);
            Err(format!(
                "no wide hero artwork available ({}); next retry in {wait_s}s",
                kind.label()
            ))
        }
    }
}

fn fetch_store_real(app_id: &str) -> Option<String> {
    let numeric = app_id
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0 && *n != 480)?;
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(4))
            .timeout(std::time::Duration::from_secs(8))
            .build()
    });
    let url = format!("{STORE_URL}?appids={numeric}&filters=screenshots,basic&l=english&cc=US");
    let response = agent
        .get(&url)
        .set("User-Agent", "RadialLauncher")
        .call()
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    let mut raw = String::new();
    response
        .into_reader()
        .take(MAX_STORE_BYTES)
        .read_to_string(&mut raw)
        .ok()?;
    Some(raw)
}

fn throttle_hero_fetch() {
    static LIMITER: std::sync::OnceLock<std::sync::Mutex<crate::artwork_queue::RateLimiter>> =
        std::sync::OnceLock::new();
    let limiter =
        LIMITER.get_or_init(|| std::sync::Mutex::new(crate::artwork_queue::RateLimiter::new(200)));
    let wait_ms = limiter
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .reserve(now_ms());
    if wait_ms > 0 {
        std::thread::sleep(std::time::Duration::from_millis(wait_ms.min(2000)));
    }
}

fn resolve_sync(unique_id: String, name: String, steam_app_id: String) -> Option<String> {
    let identity = if unique_id.trim().is_empty() {
        name
    } else {
        unique_id
    };
    if identity.trim().is_empty() || steam_app_id.trim().is_empty() {
        return None;
    }
    let dir = crate::artwork_commands::artwork_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let stem = crate::artwork_commands::cache_stem(&identity);
    let mut fetch_image = |url: &str| {
        throttle_hero_fetch();
        let mapped =
            |failure: crate::artwork_commands::RemoteFailure| (failure.kind, failure.retry_after);
        crate::artwork_commands::safe_download_image_classified(url).map_err(mapped)
    };
    resolve_hero_artwork_with(
        &dir,
        &stem,
        &steam_app_id,
        &fetch_store_real,
        &mut fetch_image,
        now_ms(),
    )
    .ok()
}

/// Returns the local path of a validated wide hero artwork, or `None`
/// when no keyless Steam asset is available (the frontend then shows the
/// designed backdrop: blurred portrait, icon on accent, or hue gradient).
#[tauri::command]
pub async fn get_hero_artwork(
    unique_id: String,
    name: String,
    steam_app_id: String,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || resolve_sync(unique_id, name, steam_app_id))
        .await
        .map_err(|error| format!("hero artwork task failed: {error}"))
}

#[cfg(test)]
#[path = "artwork_hero_tests.rs"]
mod tests;
