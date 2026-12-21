use super::endpoints::ProviderEndpoints;
use super::{classify_http_status, is_title_match, url_encode, SourceOutcome};
use crate::failure_cache::MediaFailureKind;
use crate::models::{GameMediaImageCandidate, HttpTransport, MediaResult};
use radial_core::naming::{NameCandidate, TitleSanity};
use serde_json::Value;

pub fn resolve_steam(
    raw_name: &str,
    known_app_id: Option<&str>,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
) -> SourceOutcome {
    resolve_steam_with_endpoints(
        raw_name,
        known_app_id,
        candidates,
        transport,
        &ProviderEndpoints::default(),
    )
}

pub(crate) fn resolve_steam_with_endpoints(
    raw_name: &str,
    known_app_id: Option<&str>,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
) -> SourceOutcome {
    // BUG-063: a usable numeric known id (480 excluded numerically,
    // so "0480" cannot slip through) is tried first; a NotFound there
    // falls through to title search instead of poisoning the source.
    let known_numeric = known_app_id
        .map(str::trim)
        .and_then(|id| id.parse::<u64>().ok())
        .filter(|id| *id > 0 && *id != 480)
        .map(|id| id.to_string());
    if let Some(app_id) = known_numeric.as_deref() {
        match fetch_app_details(app_id, raw_name, transport, endpoints) {
            found @ SourceOutcome::Found(_) => return found,
            SourceOutcome::Failed {
                kind: MediaFailureKind::NotFound,
                ..
            } => {
                // fall through to candidate search below
            }
            other => return other,
        }
    }

    if !TitleSanity::is_sane_name(Some(raw_name)) && candidates.is_empty() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: unsane title"),
        };
    }

    // BUG-077: one candidate's transient failure must not abort the
    // remaining candidates; the first failure is remembered and only
    // reported when no candidate matched.
    let mut first_failure: Option<SourceOutcome> = None;
    for candidate in candidates.iter().take(6) {
        if !TitleSanity::is_sane_name(Some(&candidate.name)) {
            continue;
        }
        let url = format!(
            "{}/api/storesearch/?term={}&l=english&cc=US",
            endpoints.steam_store_base.trim_end_matches('/'),
            url_encode(&candidate.name)
        );
        let resp = match transport.get(&url, &[]) {
            Ok(r) => r,
            Err(e) => {
                if first_failure.is_none() {
                    first_failure = Some(SourceOutcome::Failed {
                        kind: MediaFailureKind::Network,
                        reason: e,
                    });
                }
                continue;
            }
        };
        if resp.status >= 400 {
            if first_failure.is_none() {
                let (kind, reason) = classify_http_status(resp.status);
                first_failure = Some(SourceOutcome::Failed { kind, reason });
            }
            continue;
        }
        let Ok(json) = serde_json::from_str::<Value>(&resp.body) else {
            continue;
        };
        let Some(items) = json.get("items").and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            let Some(app_id) = item
                .get("id")
                .and_then(|v| {
                    v.as_u64()
                        .map(|n| n.to_string())
                        .or_else(|| v.as_str().map(str::to_owned))
                })
                .and_then(|id| id.trim().parse::<u64>().ok())
                .filter(|id| *id > 0 && *id != 480)
                .map(|id| id.to_string())
            else {
                continue;
            };
            let Some(store_name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            if is_title_match(&candidate.name, store_name, candidate.reduced) {
                return fetch_app_details(&app_id, raw_name, transport, endpoints);
            }
        }
    }

    first_failure.unwrap_or(SourceOutcome::Failed {
        kind: MediaFailureKind::NotFound,
        reason: String::from("no verified store result"),
    })
}

fn fetch_app_details(
    app_id: &str,
    raw_name: &str,
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
) -> SourceOutcome {
    let url = format!(
        "{}/api/appdetails?appids={}&l=english",
        endpoints.steam_store_base.trim_end_matches('/'),
        url_encode(app_id)
    );
    let resp = match transport.get(&url, &[]) {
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
    // BUG-063: the fabricated library_hero/logo URLs must not count
    // as real images (they 404 for older apps and blocked every
    // fallback source). The verified header_image is the image; the
    // fabricated hero stays only as a background *candidate* below,
    // and no fabricated logo is emitted at all.
    let hero_candidate_url = format!(
        "{}/steam/apps/{app_id}/library_hero.jpg",
        endpoints.steam_cdn_base.trim_end_matches('/')
    );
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
                        .and_then(|mp| mp.get("max"))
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
    let cdn = endpoints.steam_cdn_base.trim_end_matches('/');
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
    SourceOutcome::Found(media)
}
