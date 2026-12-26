use super::endpoints::ProviderEndpoints;
use super::{
    build_search_queries, classify_http_status, is_title_match, url_encode, SourceOutcome,
};
use crate::failure_cache::MediaFailureKind;
use crate::models::{GameMediaImageCandidate, HttpTransport, MediaResult};
use radial_core::naming::NameCandidate;
use serde_json::Value;

pub fn resolve_sgdb(
    raw_name: &str,
    override_id: Option<&str>,
    api_key: &str,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
) -> SourceOutcome {
    resolve_sgdb_with_endpoints(
        raw_name,
        override_id,
        api_key,
        candidates,
        transport,
        &ProviderEndpoints::default(),
    )
}

pub(crate) fn resolve_sgdb_with_endpoints(
    raw_name: &str,
    override_id: Option<&str>,
    api_key: &str,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
) -> SourceOutcome {
    let key = api_key.trim();
    if key.is_empty() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: missing key"),
        };
    }
    let auth = format!("Bearer {key}");
    let headers = [("Authorization", auth.as_str())];
    let api_base = endpoints.sgdb_api_base.trim_end_matches('/');

    // BUG-075: override ids are interpolated into the API path — only
    // numeric ids are honored; anything else falls back to search
    // instead of steering the bearer-authenticated request elsewhere.
    let numeric_override = override_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<u64>().ok())
        .map(|n| n.to_string());
    let game_id = if let Some(id) = numeric_override {
        id
    } else {
        match search_sgdb_game(api_base, raw_name, candidates, &headers, transport) {
            Ok(Some(id)) => id,
            Ok(None) => {
                return SourceOutcome::Failed {
                    kind: MediaFailureKind::NotFound,
                    reason: String::from("no SteamGridDB match"),
                };
            }
            Err((kind, reason)) => return SourceOutcome::Failed { kind, reason },
        }
    };

    let hero_url = format!("{api_base}/api/v2/heroes/game/{game_id}");
    let resp = match transport.get(&hero_url, &headers) {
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
            reason: String::from("invalid SteamGridDB response"),
        };
    };
    let Some(data) = json.get("data").and_then(Value::as_array) else {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("no heroes found"),
        };
    };

    let mut ranked: Vec<GameMediaImageCandidate> = data
        .iter()
        .filter_map(|item| {
            let url = item
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())?
                .to_owned();
            // BUG-075: clamp before narrowing casts; area compared in i64.
            let width = item
                .get("width")
                .and_then(Value::as_i64)
                .unwrap_or(1920)
                .clamp(0, 100_000) as i32;
            let height = item
                .get("height")
                .and_then(Value::as_i64)
                .unwrap_or(620)
                .clamp(0, 100_000) as i32;
            let score = item.get("score").and_then(Value::as_f64).unwrap_or(0.0);
            Some(GameMediaImageCandidate {
                url,
                source: String::from("SteamGridDB"),
                is_panoramic_fallback: false,
                width,
                height,
                score,
            })
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| aspect_diff_16_9(a).total_cmp(&aspect_diff_16_9(b)))
            .then_with(|| {
                (i64::from(b.width) * i64::from(b.height))
                    .cmp(&(i64::from(a.width) * i64::from(a.height)))
            })
    });
    // BUG-076: cap stored candidates (was: every hero the API returned).
    ranked.truncate(20);

    let Some(best) = ranked.first().cloned() else {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("no hero images"),
        };
    };

    let media = MediaResult {
        title: raw_name.to_owned(),
        source: String::from("SteamGridDB"),
        steam_grid_db_game_id: game_id,
        hero_url: best.url.clone(),
        poster_url: best.url,
        image_source: String::from("SteamGridDB"),
        video_source: String::from("none"),
        steam_grid_db_lookup_result: String::from("matched hero"),
        background_candidates: ranked,
        ..Default::default()
    };
    SourceOutcome::Found(media)
}

fn search_sgdb_game(
    api_base: &str,
    raw_name: &str,
    candidates: &[NameCandidate],
    headers: &[(&str, &str)],
    transport: &dyn HttpTransport,
) -> Result<Option<String>, (MediaFailureKind, String)> {
    // BUG-077: remember the first failure, keep trying candidates.
    let mut first_failure: Option<(MediaFailureKind, String)> = None;
    for candidate in build_search_queries(raw_name, candidates, 6) {
        let url = format!(
            "{api_base}/api/v2/search/autocomplete/{}",
            url_encode(&candidate.name)
        );
        let resp = match transport.get(&url, headers) {
            Ok(r) => r,
            Err(e) => {
                if first_failure.is_none() {
                    first_failure = Some((MediaFailureKind::Network, e));
                }
                continue;
            }
        };
        if resp.status >= 400 {
            if first_failure.is_none() {
                first_failure = Some(classify_http_status(resp.status));
            }
            continue;
        }
        let Ok(json) = serde_json::from_str::<Value>(&resp.body) else {
            continue;
        };
        let Some(arr) = json.get("data").and_then(Value::as_array) else {
            continue;
        };
        for item in arr {
            let Some(name) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            if is_title_match(raw_name, name, candidate.reduced) {
                if let Some(id) = item.get("id").and_then(Value::as_u64) {
                    return Ok(Some(id.to_string()));
                }
            }
        }
    }
    match first_failure {
        Some((kind, reason)) => Err((kind, reason)),
        None => Ok(None),
    }
}

fn aspect_diff_16_9(c: &GameMediaImageCandidate) -> f64 {
    if c.height <= 0 {
        return f64::MAX;
    }
    ((c.width as f64 / c.height as f64) - (16.0 / 9.0)).abs()
}
