//! Shared Steam store request queue with pacing, `Retry-After` cooldown,
//! and an in-memory cache of `IStoreBrowseService/GetItems` hashed assets.

use crate::models::{HttpResponse, HttpTransport};
use crate::sources::url_encode;
use crate::time::{Clock, SystemClock};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub const STEAM_MIN_INTERVAL_MS: i64 = 250;
pub const STEAM_DEFAULT_RATE_LIMIT_MS: i64 = 15_000;
pub const STEAM_MAX_COOLDOWN_MS: i64 = 5 * 60_000;
pub const STEAM_BROWSE_CACHE_TTL_MS: i64 = 6 * 3_600_000;

/// Verified hashed Steam store asset URLs returned by `IStoreBrowseService/GetItems`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamBrowseAssets {
    pub library_capsule: Option<String>,
    pub library_capsule_2x: Option<String>,
    pub main_capsule: Option<String>,
    pub header: Option<String>,
    pub library_hero: Option<String>,
    pub library_hero_2x: Option<String>,
}

#[derive(Debug, Default)]
struct QueueState {
    next_allowed_ms: i64,
    cooldown_until_ms: i64,
    browse_cache: HashMap<String, (i64, SteamBrowseAssets)>,
}

#[derive(Debug, Clone, Default)]
pub struct SteamRequestQueue {
    inner: Arc<Mutex<QueueState>>,
}

impl SteamRequestQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn global() -> &'static Self {
        static GLOBAL: OnceLock<SteamRequestQueue> = OnceLock::new();
        GLOBAL.get_or_init(SteamRequestQueue::new)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, QueueState> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Remaining cooldown milliseconds when Steam recently returned 429.
    pub fn cooldown_remaining_ms(&self, now_ms: i64) -> i64 {
        let state = self.lock();
        (state.cooldown_until_ms - now_ms).max(0)
    }

    pub fn record_rate_limit(&self, now_ms: i64, retry_after_secs: Option<u64>) {
        let wait_ms = retry_after_secs
            .map(|s| {
                (s as i64)
                    .saturating_mul(1000)
                    .clamp(1_000, STEAM_MAX_COOLDOWN_MS)
            })
            .unwrap_or(STEAM_DEFAULT_RATE_LIMIT_MS);
        let mut state = self.lock();
        state.cooldown_until_ms = state.cooldown_until_ms.max(now_ms.saturating_add(wait_ms));
    }

    pub fn cached_assets(&self, app_id: &str, now_ms: i64) -> Option<SteamBrowseAssets> {
        let state = self.lock();
        let (stored_at, assets) = state.browse_cache.get(app_id)?;
        (now_ms.saturating_sub(*stored_at) < STEAM_BROWSE_CACHE_TTL_MS).then(|| assets.clone())
    }

    pub fn store_assets(&self, app_id: &str, now_ms: i64, assets: SteamBrowseAssets) {
        let mut state = self.lock();
        state
            .browse_cache
            .insert(app_id.to_owned(), (now_ms, assets));
    }

    /// Perform one paced Steam HTTP GET honoring shared `Retry-After` cooldown.
    pub fn get(
        &self,
        url: &str,
        transport: &dyn HttpTransport,
        clock: &dyn Clock,
        sleep_fn: &dyn Fn(i64),
    ) -> Result<HttpResponse, String> {
        let wait_ms = {
            let mut state = self.lock();
            let now = clock.now_unix_ms();
            if state.cooldown_until_ms > now {
                let secs = ((state.cooldown_until_ms - now + 999) / 1000).max(1) as u64;
                return Ok(HttpResponse {
                    status: 429,
                    body: String::new(),
                    retry_after_secs: Some(secs),
                });
            }
            let start = now.max(state.next_allowed_ms);
            state.next_allowed_ms = start.saturating_add(STEAM_MIN_INTERVAL_MS);
            (start - now).min(2_000)
        };
        if wait_ms > 0 {
            sleep_fn(wait_ms);
        }
        let resp = transport.get(url, &[("User-Agent", "RadialLauncher/2.0")])?;
        if resp.status == 429 {
            self.record_rate_limit(clock.now_unix_ms(), resp.retry_after_secs);
        }
        Ok(resp)
    }

    /// Fetch (or reuse cached) hashed Steam store assets via keyless `IStoreBrowseService/GetItems`.
    pub fn fetch_browse_assets(
        &self,
        app_id: &str,
        browse_base: &str,
        shared_cdn_base: &str,
        transport: &dyn HttpTransport,
        clock: &dyn Clock,
        sleep_fn: &dyn Fn(i64),
    ) -> Result<Option<SteamBrowseAssets>, (u16, Option<u64>)> {
        let numeric = match app_id.trim().parse::<u64>() {
            Ok(n) if n > 0 && n != 480 => n.to_string(),
            _ => return Ok(None),
        };
        let now = clock.now_unix_ms();
        if let Some(hit) = self.cached_assets(&numeric, now) {
            return Ok(Some(hit));
        }
        let payload = format!(
            r#"{{"ids":[{{"appid":{numeric}}}],"context":{{"language":"english","country_code":"US"}},"data_request":{{"include_assets":true}}}}"#
        );
        let url = format!(
            "{}/IStoreBrowseService/GetItems/v1/?input_json={}",
            browse_base.trim_end_matches('/'),
            url_encode(&payload)
        );
        let resp = match self.get(&url, transport, clock, sleep_fn) {
            Ok(r) => r,
            Err(_) => return Err((0, None)),
        };
        if resp.status == 429 || resp.status >= 500 {
            return Err((resp.status, resp.retry_after_secs));
        }
        if resp.status != 200 {
            return Ok(None);
        }
        let Ok(json) = serde_json::from_str::<Value>(&resp.body) else {
            return Ok(None);
        };
        let parsed = parse_browse_item_assets(&json, &numeric, shared_cdn_base);
        if let Some(assets) = parsed.clone() {
            self.store_assets(&numeric, clock.now_unix_ms(), assets);
        }
        Ok(parsed)
    }

    pub fn fetch_browse_assets_live(
        &self,
        app_id: &str,
    ) -> Result<Option<SteamBrowseAssets>, (u16, Option<u64>)> {
        let transport = crate::models::UreqTransport;
        let sleep = |ms: i64| {
            if ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(ms as u64));
            }
        };
        self.fetch_browse_assets(
            app_id,
            "https://api.steampowered.com",
            "https://shared.akamai.steamstatic.com",
            &transport,
            &SystemClock,
            &sleep,
        )
    }
}

fn safe_asset_url(shared_cdn_base: &str, format_tpl: &str, file: &str) -> Option<String> {
    let trimmed = file.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.starts_with('/')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let rel = format_tpl.replace("${FILENAME}", trimmed);
    if rel.contains("..") || !rel.starts_with("steam/apps/") {
        return None;
    }
    let url = format!(
        "{}/store_item_assets/{rel}",
        shared_cdn_base.trim_end_matches('/')
    );
    (url.starts_with("https://") || url.starts_with("http://")).then_some(url)
}

/// Extract hashed asset URLs for `app_id` from an `IStoreBrowseService/GetItems` response.
pub fn parse_browse_item_assets(
    json: &Value,
    app_id: &str,
    shared_cdn_base: &str,
) -> Option<SteamBrowseAssets> {
    let items = json
        .get("response")
        .and_then(|r| r.get("store_items"))
        .and_then(Value::as_array)?;
    let target = app_id.trim().parse::<u64>().ok()?;
    let item = items.iter().find(|entry| {
        entry
            .get("appid")
            .or_else(|| entry.get("id"))
            .and_then(Value::as_u64)
            == Some(target)
    })?;
    let assets = item.get("assets")?;
    let format_tpl = assets.get("asset_url_format").and_then(Value::as_str)?;
    let pick = |key: &str| {
        assets
            .get(key)
            .and_then(Value::as_str)
            .and_then(|file| safe_asset_url(shared_cdn_base, format_tpl, file))
    };
    let out = SteamBrowseAssets {
        library_capsule: pick("library_capsule"),
        library_capsule_2x: pick("library_capsule_2x"),
        main_capsule: pick("main_capsule"),
        header: pick("header"),
        library_hero: pick("library_hero"),
        library_hero_2x: pick("library_hero_2x"),
    };
    let any = out.library_capsule.is_some()
        || out.library_capsule_2x.is_some()
        || out.main_capsule.is_some()
        || out.header.is_some()
        || out.library_hero.is_some()
        || out.library_hero_2x.is_some();
    any.then_some(out)
}
