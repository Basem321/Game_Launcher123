//! Keyless wide hero artwork cache with backoff-aware retry.
//!
//! Cache layout under `artwork/hero/`: `<stem>.<ext>` (validated wide
//! original), `<stem>.json` (provenance: source, query-stripped URL,
//! dimensions), `<stem>.retry.json` (attempts, next retry time, failure
//! kind). 429/network failures retry after 2/5/15 min (cap 1h) and honor
//! `Retry-After`; only a definitive 404 may be remembered for 24h.

use crate::artwork_ladder::{parse_store_media, pick_first_wide, steam_cdn_url, steam_wide_ladder};
use crate::artwork_queue::{is_backing_off, next_retry_at_ms, RetryKind};

#[path = "artwork_hero_fetch.rs"]
mod fetch;
#[path = "artwork_hero_local.rs"]
mod local_hero;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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
#[cfg(test)]
pub(crate) fn resolve_hero_artwork_with(
    dir: &Path,
    stem: &str,
    app_id: &str,
    fetch_store: &dyn Fn(&str) -> Option<String>,
    fetch_image: &mut dyn FnMut(&str) -> crate::artwork_ladder::FetchResult,
    now_ms: u64,
) -> Result<String, String> {
    resolve_hero_artwork_with_candidates(dir, stem, app_id, &[], fetch_store, fetch_image, now_ms)
}

#[allow(clippy::too_many_arguments)]
fn save_hero_bytes(
    dir: &Path,
    stem: &str,
    source: &str,
    url: &str,
    bytes: &[u8],
    dims: (u32, u32),
    app_id: &str,
    now_ms: u64,
) -> Result<String, String> {
    let hero = hero_dir(dir);
    std::fs::create_dir_all(&hero).map_err(|e| format!("hero cache dir failed: {e}"))?;
    let ext = crate::artwork_commands::image_extension(bytes).unwrap_or("jpg");
    let file_name = format!("{stem}.{ext}");
    let tmp = hero.join(format!(".{stem}.tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("hero cache write failed: {e}"))?;
    let final_path = hero.join(&file_name);
    std::fs::rename(&tmp, &final_path).map_err(|e| format!("hero cache rename failed: {e}"))?;
    let meta = json!({
        "file": file_name,
        "source": source,
        "url": if url.is_empty() { String::new() } else { redacted_url(url) },
        "logoUrl": crate::artwork_ladder::steam_logo_url(app_id),
        "width": dims.0,
        "height": dims.1,
        "atMs": now_ms,
    });
    let _ = std::fs::write(hero.join(format!("{stem}.json")), meta.to_string());
    clear_retry(dir, stem);
    Ok(final_path.to_string_lossy().into_owned())
}

/// Same as `resolve_hero_artwork_with` but tries resolver-provided wide
/// candidates (IGDB / SteamGridDB / Steam, already ranked by resolution)
/// before the keyless Steam ladder. Every candidate is downloaded and
/// validated (magic bytes, dimensions, wide aspect, size cap) before use.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_hero_artwork_with_candidates(
    dir: &Path,
    stem: &str,
    app_id: &str,
    extra_candidates: &[(&'static str, String)],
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
    let has_steam_id = steam_cdn_url(app_id, "header.jpg").is_some();
    if !has_steam_id && extra_candidates.is_empty() {
        return Err("no verified wide artwork candidate".into());
    }
    let store = if has_steam_id {
        fetch_store(app_id)
            .map(|raw| parse_store_media(&raw))
            .unwrap_or_default()
    } else {
        Default::default()
    };
    let mut ladder: Vec<(&'static str, String)> = Vec::new();
    for (source, url) in extra_candidates {
        let url = url.trim();
        if !url.is_empty() && !ladder.iter().any(|(_, existing)| existing == url) {
            ladder.push((*source, url.to_owned()));
        }
    }
    for (source, url) in steam_wide_ladder(app_id, &store) {
        if !ladder.iter().any(|(_, existing)| existing == &url) {
            ladder.push((source, url));
        }
    }
    if ladder.is_empty() {
        return Err("no verified wide artwork candidate".into());
    }
    match pick_first_wide(&ladder, fetch_image) {
        Ok((source, url, bytes, dims)) => {
            save_hero_bytes(dir, stem, &source, &url, &bytes, dims, app_id, now_ms)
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

fn source_label(source: &str) -> &'static str {
    match source.trim().to_ascii_lowercase().as_str() {
        "igdb" => "IGDB",
        "steamgriddb" => "SteamGridDB",
        "steam" => "Steam",
        _ => "Resolver",
    }
}

fn resolve_sync(unique_id: String, name: String, steam_app_id: String) -> Option<String> {
    let identity = if unique_id.trim().is_empty() {
        name.clone()
    } else {
        unique_id.clone()
    };
    if identity.trim().is_empty() {
        return None;
    }
    let dir = crate::artwork_commands::artwork_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let stem = crate::artwork_commands::cache_stem(&identity);
    if let Some(path) =
        local_hero::resolve_local_own_banner(&dir, &stem, &unique_id, &name, now_ms())
    {
        return Some(path);
    }
    let media = crate::media_commands::resolve_card_media_sync(&unique_id, &name, &steam_app_id);
    let extra: Vec<(&'static str, String)> = media
        .background_candidates
        .iter()
        .take(6)
        .map(|candidate| (source_label(&candidate.source), candidate.url.clone()))
        .collect();
    let effective_app_id = if media.app_id.trim().is_empty() {
        steam_app_id.as_str()
    } else {
        media.app_id.trim()
    };
    let mut fetch_image = |url: &str| {
        fetch::throttle_hero_fetch();
        let mapped =
            |failure: crate::artwork_commands::RemoteFailure| (failure.kind, failure.retry_after);
        crate::artwork_commands::safe_download_image_classified(url).map_err(mapped)
    };
    resolve_hero_artwork_with_candidates(
        &dir,
        &stem,
        effective_app_id,
        &extra,
        &fetch::fetch_store_real,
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
