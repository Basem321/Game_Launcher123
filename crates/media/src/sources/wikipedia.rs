use super::endpoints::ProviderEndpoints;
use super::{
    build_search_queries, classify_http_status, is_title_match, url_encode, SourceOutcome,
};
use crate::failure_cache::MediaFailureKind;
use crate::models::{HttpTransport, MediaResult};
use radial_core::naming::{joined_search_form, NameCandidate};
use serde_json::Value;

/// True only when a Wikipedia REST summary clearly describes a video game
/// (never a disambiguation page, anatomy article, software tool, etc.).
pub fn is_wikipedia_video_game(json: &Value) -> bool {
    if json
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|t| t.eq_ignore_ascii_case("disambiguation"))
    {
        return false;
    }
    let desc = json
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let extract = json
        .get("extract")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if desc.contains("topics referred to by the same term")
        || extract.contains("may refer to:")
        || desc.contains("disambiguation")
    {
        return false;
    }
    const GAME_PHRASES: &[&str] = &[
        "video game",
        "computer game",
        "role-playing game",
        "action-adventure game",
        "adventure game",
        "first-person shooter",
        "third-person shooter",
        "horror game",
        "survival game",
        "survival horror",
        "puzzle game",
        "platform game",
        "platformer",
        "strategy game",
        "simulation game",
        "racing game",
        "fighting game",
        "indie game",
        "sandbox game",
        "roguelike",
        "metroidvania",
        "visual novel",
        "multiplayer online battle arena",
        "battle royale game",
        "tactical shooter",
        "stealth game",
        "rhythm game",
        "action game",
        "game developed by",
        "game published by",
    ];
    GAME_PHRASES
        .iter()
        .any(|phrase| desc.contains(phrase) || extract.contains(phrase))
}

fn wikipedia_slugs(raw_name: &str, candidates: &[NameCandidate]) -> Vec<String> {
    let mut slugs = Vec::new();
    let mut push = |slug: String| {
        if !slug.is_empty() && !slugs.iter().any(|s: &String| s.eq_ignore_ascii_case(&slug)) {
            slugs.push(slug);
        }
    };
    let queries = build_search_queries(raw_name, candidates, 3);
    if let Some(joined) = joined_search_form(raw_name) {
        push(format!("{}_(video_game)", joined.replace(' ', "_")));
    }
    let clean_raw = raw_name.trim().replace(' ', "_");
    if !clean_raw.is_empty() {
        push(format!("{clean_raw}_(video_game)"));
    }
    for q in queries {
        push(q.name.replace(' ', "_"));
    }
    slugs.truncate(6);
    slugs
}

pub fn resolve_wikipedia(
    raw_name: &str,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
) -> SourceOutcome {
    resolve_wikipedia_with_endpoints(
        raw_name,
        candidates,
        transport,
        &ProviderEndpoints::default(),
    )
}

pub(crate) fn resolve_wikipedia_with_endpoints(
    raw_name: &str,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
) -> SourceOutcome {
    // BUG-077: first transient failure is remembered; later candidates
    // still get their chance.
    let api_base = endpoints.wikipedia_api_base.trim_end_matches('/');
    let mut first_failure: Option<SourceOutcome> = None;
    for raw_slug in wikipedia_slugs(raw_name, candidates) {
        let slug = url_encode(&raw_slug);
        let url = format!("{api_base}/api/rest_v1/page/summary/{slug}");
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
        if resp.status == 404 {
            continue;
        }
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
        // Strip Wikipedia's " (video game)" disambiguator before matching the full effective title.
        let title = json.get("title").and_then(Value::as_str).unwrap_or("");
        let clean_title = title.strip_suffix(" (video game)").unwrap_or(title).trim();
        if !is_title_match(raw_name, clean_title, true) || !is_wikipedia_video_game(&json) {
            continue;
        }
        let extract = json.get("extract").and_then(Value::as_str).unwrap_or("");
        let img = json
            .get("originalimage")
            .and_then(|v| v.get("source"))
            .and_then(Value::as_str)
            .or_else(|| {
                json.get("thumbnail")
                    .and_then(|v| v.get("source"))
                    .and_then(Value::as_str)
            })
            .unwrap_or("");
        if img.is_empty() && extract.is_empty() {
            continue;
        }
        let media = MediaResult {
            title: if title.is_empty() {
                raw_name.to_owned()
            } else {
                title.to_owned()
            },
            source: String::from("Wikipedia"),
            description: extract.to_owned(),
            hero_url: img.to_owned(),
            poster_url: img.to_owned(),
            image_source: if img.is_empty() {
                String::new()
            } else {
                String::from("Wikipedia")
            },
            video_source: String::from("none"),
            ..Default::default()
        };
        return SourceOutcome::Found(media);
    }

    first_failure.unwrap_or(SourceOutcome::Failed {
        kind: MediaFailureKind::NotFound,
        reason: String::from("no Wikipedia summary match"),
    })
}
