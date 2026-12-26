#[path = "igdb_mapper.rs"]
mod igdb_mapper;
#[path = "igdb_state.rs"]
mod igdb_state;
pub use igdb_state::IgdbClientState;

use super::endpoints::ProviderEndpoints;
use super::{
    build_search_queries, classify_http_status, is_title_match, url_encode, SourceOutcome,
};
use crate::failure_cache::MediaFailureKind;
use crate::models::{HttpResponse, HttpTransport, MediaCredentials};
use crate::time::Clock;
use igdb_mapper::map_igdb_game;
use radial_core::naming::{NameCandidate, NameCleaner};
use serde_json::Value;

#[allow(clippy::too_many_arguments)]
pub fn resolve_igdb(
    raw_name: &str,
    override_id: Option<&str>,
    candidates: &[NameCandidate],
    creds: &MediaCredentials,
    state: &mut IgdbClientState,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    transport: &dyn HttpTransport,
) -> SourceOutcome {
    resolve_igdb_with_endpoints(
        raw_name,
        override_id,
        candidates,
        creds,
        state,
        clock,
        sleep_fn,
        transport,
        &ProviderEndpoints::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_igdb_with_endpoints(
    raw_name: &str,
    override_id: Option<&str>,
    candidates: &[NameCandidate],
    creds: &MediaCredentials,
    state: &mut IgdbClientState,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
) -> SourceOutcome {
    if creds.igdb_client_id.trim().is_empty() || creds.igdb_client_secret.trim().is_empty() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: missing key"),
        };
    }

    let mut token = match state.ensure_token_at(
        &endpoints.twitch_oauth_url,
        &creds.igdb_client_id,
        &creds.igdb_client_secret,
        clock,
        transport,
    ) {
        Ok(t) => t,
        Err((kind, reason)) => return SourceOutcome::Failed { kind, reason },
    };

    if let Some(id) = override_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(num_id) = id.parse::<u64>() {
            let query = format!(
                "fields name,summary,genres.name,cover.image_id,artworks.image_id,screenshots.image_id,videos.video_id,url;\nwhere id = {num_id};"
            );
            // BUG-062: the override path gets the same 401-refresh
            // treatment as the candidate path.
            let resp = match post_games_with_refresh(
                state, &query, creds, &mut token, clock, sleep_fn, transport, endpoints,
            ) {
                Ok(r) => r,
                Err((kind, reason)) => return SourceOutcome::Failed { kind, reason },
            };
            if resp.status >= 400 {
                let (kind, reason) = classify_http_status(resp.status);
                return SourceOutcome::Failed { kind, reason };
            }
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&resp.body) {
                if let Some(first) = arr.first() {
                    let mut media = map_igdb_game(first, raw_name, &endpoints.igdb_image_base);
                    media.igdb_game_id = num_id.to_string();
                    media.igdb_lookup_result = format!("manual override id {num_id}");
                    return SourceOutcome::Found(media);
                }
            }
        }
    }

    let mut first_failure: Option<(MediaFailureKind, String)> = None;
    for candidate in build_search_queries(raw_name, candidates, 6) {
        let clean = NameCleaner::clean(&candidate.name);
        if clean.len() < 2 {
            continue;
        }
        let escaped = escape_igdb_query(&clean);
        let query = format!(
            "search \"{escaped}\";\nfields name,summary,genres.name,cover.image_id,artworks.image_id,screenshots.image_id,videos.video_id,url;\nwhere version_parent = null;\nlimit 5;"
        );
        let resp = match post_games_with_refresh(
            state, &query, creds, &mut token, clock, sleep_fn, transport, endpoints,
        ) {
            Ok(r) => r,
            Err((kind, reason)) => {
                if first_failure.is_none() {
                    first_failure = Some((kind, reason));
                }
                continue;
            }
        };
        if resp.status >= 400 {
            // BUG-077: remember and try the next candidate.
            if first_failure.is_none() {
                first_failure = Some(classify_http_status(resp.status));
            }
            continue;
        }
        let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&resp.body) else {
            continue;
        };
        if let Some(best) = arr
            .iter()
            .filter_map(|entry| {
                let entry_name = entry.get("name").and_then(Value::as_str)?;
                is_title_match(raw_name, entry_name, candidate.reduced)
                    .then(|| (score_igdb_match(raw_name, entry_name), entry))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, entry)| entry)
        {
            let mut media = map_igdb_game(best, raw_name, &endpoints.igdb_image_base);
            media.igdb_lookup_result = format!("matched with '{}'", candidate.name);
            return SourceOutcome::Found(media);
        }
    }

    match first_failure {
        Some((kind, reason)) => SourceOutcome::Failed { kind, reason },
        None => SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("no IGDB candidate match"),
        },
    }
}

/// Posts a games query, refreshing the OAuth token once on 401 and
/// updating the caller's token so later candidates reuse the fresh
/// token instead of re-401ing per candidate (BUG-062).
#[allow(clippy::too_many_arguments)]
fn post_games_with_refresh(
    state: &mut IgdbClientState,
    query: &str,
    creds: &MediaCredentials,
    token: &mut String,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
) -> Result<HttpResponse, (MediaFailureKind, String)> {
    let games_url = format!("{}/v4/games", endpoints.igdb_api_base.trim_end_matches('/'));
    let resp = state.post_with_rate_limit(
        &games_url,
        query,
        &creds.igdb_client_id,
        token,
        clock,
        sleep_fn,
        transport,
    )?;
    if resp.status != 401 {
        return Ok(resp);
    }
    state.invalidate_token();
    let fresh = state.ensure_token_at(
        &endpoints.twitch_oauth_url,
        &creds.igdb_client_id,
        &creds.igdb_client_secret,
        clock,
        transport,
    )?;
    *token = fresh;
    match state.post_with_rate_limit(
        &games_url,
        query,
        &creds.igdb_client_id,
        token,
        clock,
        sleep_fn,
        transport,
    ) {
        Ok(retry_resp) => Ok(retry_resp),
        // Keep the original 401 so the caller classifies it accurately.
        Err(_) => Ok(resp),
    }
}

pub fn escape_igdb_query(input: &str) -> String {
    input.replace('\\', "\\\\").replace('"', "\\\"")
}

fn score_igdb_match(candidate: &str, entry_name: &str) -> u32 {
    let nc = radial_core::naming::NameNormalizer::normalize(candidate);
    let ne = radial_core::naming::NameNormalizer::normalize(entry_name);
    if !nc.is_empty() && nc == ne {
        return 1000;
    }
    if candidate.eq_ignore_ascii_case(entry_name) {
        return 900;
    }
    if !nc.is_empty() && ne.starts_with(&nc) {
        return 500_u32.saturating_sub((ne.len().saturating_sub(nc.len())) as u32);
    }
    100_u32.saturating_sub(ne.len().abs_diff(nc.len()) as u32)
}
