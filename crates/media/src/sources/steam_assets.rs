//! Steam appdetails parsing and hashed-asset attachment via
//! `IStoreBrowseService/GetItems`.

use crate::failure_cache::MediaFailureKind;
use crate::models::{GameMediaImageCandidate, HttpTransport, MediaResult};
use crate::sources::endpoints::ProviderEndpoints;
use crate::sources::{classify_http_status, url_encode, SourceOutcome};
use crate::steam_queue::SteamRequestQueue;
use crate::time::Clock;
use serde_json::Value;

pub(super) fn fetch_app_details(
    app_id: &str,
    raw_name: &str,
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
    queue: &SteamRequestQueue,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
) -> SourceOutcome {
    let url = format!(
        "{}/api/appdetails?appids={}&l=english&cc=US",
        endpoints.steam_store_base.trim_end_matches('/'),
        url_encode(app_id)
    );
    let resp = match queue.get(&url, transport, clock, sleep_fn) {
        Ok(r) => r,
        Err(e) => {
            return SourceOutcome::Failed {
                kind: MediaFailureKind::Network,
                reason: e,
            };
        }
    };
    if resp.status >= 400 {
        let (kind, reason) = classify_http_status(resp.status);
        return SourceOutcome::Failed { kind, reason };
    }
    let Ok(json) = serde_json::from_str::<Value>(&resp.body) else {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("invalid appdetails JSON"),
        };
    };
    let Some(entry) = json.get(app_id) else {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("missing appid entry"),
        };
    };
    if !entry
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("appdetails success=false"),
        };
    }
    let Some(data) = entry.get("data") else {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("missing data"),
        };
    };

    let title = data
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(raw_name)
        .to_owned();
    let desc = data
        .get("short_description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let genre = data
        .get("genres")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|g| g.get("description"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let header = data
        .get("header_image")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let cdn = endpoints.steam_cdn_base.trim_end_matches('/');
    let hero_candidate_url = format!("{cdn}/steam/apps/{app_id}/library_hero.jpg");
    let video_url = data
        .get("movies")
        .and_then(Value::as_array)
        .and_then(|m| m.first())
        .and_then(|mv| {
            mv.get("hls_h264")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    mv.get("mp4")
                        .and_then(|mp| mp.get("max").or_else(|| mp.get("480")))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| {
                    mv.get("webm")
                        .and_then(|wb| wb.get("max").or_else(|| wb.get("480")))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
        })
        .unwrap_or("")
        .to_owned();

    let mut media = MediaResult::default();
    media.title = title;
    media.app_id = app_id.to_owned();
    media.source = String::from("Steam");
    media.genre = genre;
    media.description = desc;
    media.hero_url = header.clone();
    media.poster_url = header;
    media.video_url = video_url.clone();
    media.video_type = if video_url.is_empty() {
        String::new()
    } else if video_url.contains(".m3u8") {
        String::from("hls")
    } else {
        String::from("mp4")
    };
    media.image_source = String::from("Steam");
    media.video_source = if media.video_url.is_empty() {
        String::from("none")
    } else {
        String::from("Steam")
    };
    media.steam_lookup_result = format!("matched appId {app_id}");
    media.portrait_candidates.push(GameMediaImageCandidate {
        url: format!("{cdn}/steam/apps/{app_id}/library_600x900.jpg"),
        source: String::from("Steam"),
        is_panoramic_fallback: false,
        width: 600,
        height: 900,
        score: 9.0,
    });
    media.background_candidates.push(GameMediaImageCandidate {
        url: hero_candidate_url,
        source: String::from("Steam"),
        is_panoramic_fallback: false,
        width: 1920,
        height: 620,
        score: 10.0,
    });
    if let Some(shots) = data.get("screenshots").and_then(Value::as_array) {
        for shot in shots.iter().take(3) {
            let Some(url) = shot.get("path_full").and_then(Value::as_str) else {
                continue;
            };
            let url = url.trim();
            let allowed = url.starts_with("https://")
                && (url.contains(".steamstatic.com/") || url.contains(".akamaized.net/"))
                && !url.chars().any(|c| c.is_whitespace() || c.is_control());
            if !allowed || media.background_candidates.iter().any(|c| c.url == url) {
                continue;
            }
            media.background_candidates.push(GameMediaImageCandidate {
                url: url.to_owned(),
                source: String::from("Steam"),
                is_panoramic_fallback: false,
                width: 1920,
                height: 1080,
                score: 7.5,
            });
        }
    }
    attach_browse_assets(
        &mut media, app_id, queue, transport, clock, sleep_fn, endpoints,
    );
    SourceOutcome::Found(media)
}

/// Attach hashed `store_item_assets` portrait and hero candidates ahead of
/// legacy `steam/apps/<id>/...` URLs. Never fails the parent Steam lookup on
/// 404/network/429 (caller still has legacy URLs as fallback).
pub(super) fn attach_browse_assets(
    media: &mut MediaResult,
    app_id: &str,
    queue: &SteamRequestQueue,
    transport: &dyn HttpTransport,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    endpoints: &ProviderEndpoints,
) {
    let Ok(Some(assets)) = queue.fetch_browse_assets(
        app_id,
        &endpoints.steam_browse_base,
        &endpoints.steam_shared_cdn_base,
        transport,
        clock,
        sleep_fn,
    ) else {
        return;
    };
    let mut portraits = Vec::new();
    for (url, w, h, score) in [
        (assets.library_capsule_2x, 1200, 1800, 10.0),
        (assets.library_capsule, 600, 900, 9.5),
    ] {
        if let Some(url) = url {
            portraits.push(GameMediaImageCandidate {
                url,
                source: String::from("Steam"),
                is_panoramic_fallback: false,
                width: w,
                height: h,
                score,
            });
        }
    }
    if !portraits.is_empty() {
        portraits.append(&mut media.portrait_candidates);
        media.portrait_candidates = portraits;
    }

    let mut wides = Vec::new();
    for (url, w, h, score) in [
        (assets.library_hero_2x, 3840, 1240, 10.5),
        (assets.library_hero, 1920, 620, 10.2),
    ] {
        if let Some(url) = url {
            wides.push(GameMediaImageCandidate {
                url,
                source: String::from("Steam"),
                is_panoramic_fallback: false,
                width: w,
                height: h,
                score,
            });
        }
    }
    if !wides.is_empty() {
        wides.append(&mut media.background_candidates);
        media.background_candidates = wides;
    }
}
