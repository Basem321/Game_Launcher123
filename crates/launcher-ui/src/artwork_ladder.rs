//! Keyless Steam artwork ladder (no API key, no scraping):
//! wide hero: `library_hero.jpg` -> first 3 store screenshots ->
//! `background_raw` -> `page_bg_generated_v6b.jpg` -> `header.jpg` last.
//! Portrait: `library_600x900.jpg` -> `capsule_616x353.jpg` -> `header.jpg`.
//! Logo: `logo.png`. Every candidate is validated by HTTP 200 + magic bytes +
//! dimensions (wide: width >= 1280, ratio >= 1.3) + 20 MB cap before use.

use crate::artwork_queue::RetryKind;

pub(crate) const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const CDN_BASE: &str = "https://cdn.akamai.steamstatic.com/steam/apps";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StoreMedia {
    pub screenshots: Vec<String>,
    pub background_raw: Option<String>,
}

pub(crate) fn steam_cdn_url(app_id: &str, file: &str) -> Option<String> {
    let numeric = app_id.trim().parse::<u64>().ok()?;
    if numeric == 0 || numeric == 480 {
        return None;
    }
    Some(format!("{CDN_BASE}/{numeric}/{file}"))
}

pub(crate) fn steam_header_url(app_id: &str) -> Option<String> {
    steam_cdn_url(app_id, "header.jpg")
}

pub(crate) fn steam_logo_url(app_id: &str) -> Option<String> {
    steam_cdn_url(app_id, "logo.png")
}

#[cfg(test)]
pub(crate) fn steam_portrait_ladder(app_id: &str) -> Vec<(&'static str, String)> {
    ["library_600x900.jpg", "capsule_616x353.jpg", "header.jpg"]
        .into_iter()
        .filter_map(|file| steam_cdn_url(app_id, file).map(|url| ("Steam", url)))
        .collect()
}

/// Portrait ladder with hashed `IStoreBrowseService/GetItems` capsule URLs
/// tried ahead of legacy `steam/apps/<id>/library_600x900.jpg` URLs.
#[cfg(test)]
pub(crate) fn steam_portrait_ladder_with_assets(
    app_id: &str,
    assets: Option<&radial_media::steam_queue::SteamBrowseAssets>,
) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut push = |url: String| {
        if !url.trim().is_empty() && !out.iter().any(|(_, existing)| existing == &url) {
            out.push(("Steam", url));
        }
    };
    if let Some(assets) = assets {
        if let Some(u) = &assets.library_capsule_2x {
            push(u.clone());
        }
        if let Some(u) = &assets.library_capsule {
            push(u.clone());
        }
    }
    for (_, url) in steam_portrait_ladder(app_id) {
        push(url);
    }
    out
}

fn store_asset_allowed(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw.trim()) else {
        return false;
    };
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host.ends_with(".steamstatic.com")
        || host.ends_with(".akamaized.net")
        || host == "steamstatic.com"
}

/// Ordered, de-duplicated wide candidates for a verified AppID.
pub(crate) fn steam_wide_ladder(app_id: &str, store: &StoreMedia) -> Vec<(&'static str, String)> {
    let mut attempts: Vec<(&'static str, String)> = Vec::new();
    let mut push = |source: &'static str, url: String| {
        if url.trim().is_empty() || attempts.iter().any(|(_, existing)| existing == &url) {
            return;
        }
        attempts.push((source, url));
    };
    if let Some(url) = steam_cdn_url(app_id, "library_hero.jpg") {
        push("Steam library hero", url);
    }
    for url in store
        .screenshots
        .iter()
        .filter(|url| store_asset_allowed(url))
        .take(3)
    {
        push("Steam screenshot", url.trim().to_owned());
    }
    if let Some(raw) = store.background_raw.as_deref() {
        if store_asset_allowed(raw) {
            push("Steam background", raw.trim().to_owned());
        }
    }
    if let Some(url) = steam_cdn_url(app_id, "page_bg_generated_v6b.jpg") {
        push("Steam page background", url);
    }
    if let Some(url) = steam_header_url(app_id) {
        push("Steam header", url);
    }
    attempts
}

/// Parses the keyless Steam store appdetails response (or its `data` object).
pub(crate) fn parse_store_media(raw: &str) -> StoreMedia {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return StoreMedia::default();
    };
    let data = if value.get("data").is_some() {
        &value["data"]
    } else if value.get("screenshots").is_some() || value.get("background_raw").is_some() {
        &value
    } else if let Some(first) = value.as_object().and_then(|obj| obj.values().next()) {
        if first.get("success").and_then(serde_json::Value::as_bool) == Some(false) {
            return StoreMedia::default();
        }
        &first["data"]
    } else {
        return StoreMedia::default();
    };
    let screenshots = data
        .get("screenshots")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("path_full").and_then(serde_json::Value::as_str))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let background_raw = data
        .get("background_raw")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    StoreMedia {
        screenshots,
        background_raw,
    }
}

/// Magic-byte + dimension validation for a wide hero asset.
pub(crate) fn validate_wide_bytes(bytes: &[u8]) -> Result<(u32, u32), RetryKind> {
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return Err(RetryKind::InvalidImage);
    }
    if crate::artwork_commands::image_extension(bytes).is_none() {
        return Err(RetryKind::InvalidImage);
    }
    let dims = crate::artwork_dims::image_dimensions(bytes).ok_or(RetryKind::InvalidImage)?;
    if !crate::artwork_dims::is_wide_dimensions(dims.0, dims.1) {
        return Err(RetryKind::InvalidImage);
    }
    Ok(dims)
}

pub(crate) type WideHit = (String, String, Vec<u8>, (u32, u32));
pub(crate) type WideFailure = (RetryKind, Option<String>);
pub(crate) type FetchResult = Result<Vec<u8>, WideFailure>;

/// Tries candidates in order; the first validated wide image wins. If all
/// fail, returns the most actionable failure (transient beats NotFound).
pub(crate) fn pick_first_wide(
    candidates: &[(&'static str, String)],
    fetch: &mut dyn FnMut(&str) -> FetchResult,
) -> Result<WideHit, WideFailure> {
    let mut failure: Option<(RetryKind, Option<String>)> = None;
    let mut record = |kind: RetryKind, retry_after: Option<String>| {
        let replace = match &failure {
            None => true,
            Some((existing, _)) => {
                matches!(existing, RetryKind::NotFound | RetryKind::InvalidImage)
                    && !matches!(kind, RetryKind::NotFound | RetryKind::InvalidImage)
            }
        };
        if replace {
            failure = Some((kind, retry_after));
        }
    };
    for (source, url) in candidates {
        match fetch(url) {
            Ok(bytes) => match validate_wide_bytes(&bytes) {
                Ok(dims) => return Ok(((*source).to_owned(), url.clone(), bytes, dims)),
                Err(kind) => record(kind, None),
            },
            Err((kind, retry_after)) => record(kind, retry_after),
        }
    }
    Err(failure.unwrap_or((RetryKind::NotFound, None)))
}

#[cfg(test)]
#[path = "artwork_ladder_tests.rs"]
mod tests;
