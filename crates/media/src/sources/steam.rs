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
    if let Some(app_id) = known_app_id
        .map(str::trim)
        .filter(|id| !id.is_empty() && *id != "480")
    {
        return fetch_app_details(app_id, raw_name, transport);
    }

    if !TitleSanity::is_sane_name(Some(raw_name)) && candidates.is_empty() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: unsane title"),
        };
    }

    for candidate in candidates.iter().take(6) {
        if !TitleSanity::is_sane_name(Some(&candidate.name)) {
            continue;
        }
        let url = format!(
            "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
            url_encode(&candidate.name)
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
                .filter(|id| id != "480" && !id.is_empty())
            else {
                continue;
            };
            let Some(store_name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            if is_title_match(&candidate.name, store_name, candidate.reduced) {
                return fetch_app_details(&app_id, raw_name, transport);
            }
        }
    }

    SourceOutcome::Failed {
        kind: MediaFailureKind::NotFound,
        reason: String::from("no verified store result"),
    }
}

fn fetch_app_details(app_id: &str, raw_name: &str, transport: &dyn HttpTransport) -> SourceOutcome {
    let url = format!(
        "https://store.steampowered.com/api/appdetails?appids={}&l=english",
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
    let hero_url =
        format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/library_hero.jpg");
    let logo_url = format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/logo.png");
    let video_url = data
        .get("movies")
        .and_then(Value::as_array)
        .and_then(|m| m.first())
        .and_then(|mv| {
            mv.get("hls_h264").and_then(Value::as_str).or_else(|| {
                mv.get("mp4")
                    .and_then(|mp| mp.get("max"))
                    .and_then(Value::as_str)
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
    media.hero_url = hero_url.clone();
    media.poster_url = if header.is_empty() {
        hero_url.clone()
    } else {
        header
    };
    media.logo_url = logo_url;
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
    media.background_candidates.push(GameMediaImageCandidate {
        url: hero_url,
        source: String::from("Steam"),
        is_panoramic_fallback: false,
        width: 1920,
        height: 620,
        score: 10.0,
    });
    SourceOutcome::Found(media)
}
