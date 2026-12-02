use super::{classify_http_status, is_title_match, url_encode, SourceOutcome};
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
    let key = api_key.trim();
    if key.is_empty() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: missing key"),
        };
    }
    let auth = format!("Bearer {key}");
    let headers = [("Authorization", auth.as_str())];

    let game_id = if let Some(id) = override_id.map(str::trim).filter(|s| !s.is_empty()) {
        id.to_owned()
    } else {
        match search_sgdb_game(candidates, &headers, transport) {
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

    let hero_url = format!("https://www.steamgriddb.com/api/v2/heroes/game/{game_id}");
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
            let url = item.get("url").and_then(Value::as_str)?.to_owned();
            let width = item.get("width").and_then(Value::as_i64).unwrap_or(1920) as i32;
            let height = item.get("height").and_then(Value::as_i64).unwrap_or(620) as i32;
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
            .then_with(|| (b.width * b.height).cmp(&(a.width * a.height)))
    });

    let Some(best) = ranked.first().cloned() else {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("no hero images"),
        };
    };

    let mut media = MediaResult::default();
    media.title = raw_name.to_owned();
    media.source = String::from("SteamGridDB");
    media.steam_grid_db_game_id = game_id;
    media.hero_url = best.url.clone();
    media.poster_url = best.url;
    media.image_source = String::from("SteamGridDB");
    media.video_source = String::from("none");
    media.steam_grid_db_lookup_result = String::from("matched hero");
    media.background_candidates = ranked;
    SourceOutcome::Found(media)
}

fn search_sgdb_game(
    candidates: &[NameCandidate],
    headers: &[(&str, &str)],
    transport: &dyn HttpTransport,
) -> Result<Option<String>, (MediaFailureKind, String)> {
    for candidate in candidates.iter().take(6) {
        let url = format!(
            "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
            url_encode(&candidate.name)
        );
        let resp = transport
            .get(&url, headers)
            .map_err(|e| (MediaFailureKind::Network, e))?;
        if resp.status >= 400 {
            return Err(classify_http_status(resp.status));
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
            if is_title_match(&candidate.name, name, candidate.reduced) {
                if let Some(id) = item.get("id").and_then(Value::as_u64) {
                    return Ok(Some(id.to_string()));
                }
            }
        }
    }
    Ok(None)
}

fn aspect_diff_16_9(c: &GameMediaImageCandidate) -> f64 {
    if c.height <= 0 {
        return f64::MAX;
    }
    ((c.width as f64 / c.height as f64) - (16.0 / 9.0)).abs()
}
