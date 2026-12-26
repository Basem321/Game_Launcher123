//! IGDB and SteamGridDB resolution through the media Worker with validated
//! stored provider IDs. Manual overrides are always trusted; non-manual
//! `media_ids.json` IDs are never served without title verification.

use crate::failure_cache::MediaFailureKind;
use crate::models::HttpTransport;
use crate::online::OnlineMediaConfig;
use crate::sources::endpoints::ProviderEndpoints;
use crate::sources::{build_search_queries, is_title_match, url_encode, SourceOutcome};
use crate::time::Clock;
use crate::worker_client::{CircuitBreaker, WorkerClient, WorkerError};
use crate::worker_parse::{parse_worker_candidates, parse_worker_game, WorkerCandidate};
use crate::worker_parse_sgdb::{parse_sgdb_art, parse_sgdb_match};
use radial_core::naming::{NameCandidate, NameCleaner};

fn numeric_id(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() || text.len() > 12 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    (text.parse::<u64>().ok()? > 0).then_some(text.to_owned())
}

fn steam_param(app_id: Option<&str>) -> Option<String> {
    let numeric = app_id?.trim().parse::<u64>().ok()?;
    (numeric > 0 && numeric != 480).then(|| numeric.to_string())
}

fn error_outcome(error: &WorkerError) -> SourceOutcome {
    if error.is_skip() {
        return SourceOutcome::Skipped {
            reason: format!("skipped: {}", error.reason),
        };
    }
    SourceOutcome::Failed {
        kind: error.failure_kind(),
        reason: error.reason.clone(),
    }
}

fn not_found(reason: &str) -> SourceOutcome {
    SourceOutcome::Failed {
        kind: MediaFailureKind::NotFound,
        reason: reason.to_owned(),
    }
}

fn bad_payload(what: &str) -> SourceOutcome {
    SourceOutcome::Failed {
        kind: MediaFailureKind::Network,
        reason: format!("media service returned an invalid {what} payload"),
    }
}

fn candidate_query(candidate: &str, steam: Option<&str>) -> String {
    let mut path = format!("/v1/match?title={}", url_encode(candidate.trim()));
    if let Some(steam) = steam {
        path.push_str(&format!("&steam={steam}"));
    }
    path
}

fn sgdb_match_url(query: &str, steam: Option<&str>) -> String {
    let mut path = format!("/v1/sgdb/match?title={}", url_encode(query));
    if let Some(steam) = steam {
        path.push_str(&format!("&steam={steam}"));
    }
    path
}

/// An exact Steam AppID match (score 1) bypasses the title gate; everything
/// else must pass `is_title_match` against the full effective name.
fn pick_candidate(
    raw_name: &str,
    reduced: bool,
    steam_match: bool,
    parsed: &[WorkerCandidate],
) -> Option<WorkerCandidate> {
    if steam_match {
        if let Some(exact) = parsed.iter().find(|c| c.score >= 0.999) {
            return Some(exact.clone());
        }
    }
    parsed
        .iter()
        .filter(|c| is_title_match(raw_name, &c.name, reduced))
        .max_by(|a, b| a.score.total_cmp(&b.score))
        .cloned()
}

fn fetch_igdb_game(
    client: &WorkerClient<'_>,
    id: &str,
    label: String,
    endpoints: &ProviderEndpoints,
) -> SourceOutcome {
    match client.get_json(&format!("/v1/game/{id}")) {
        Ok(Some(json)) => match parse_worker_game(&json, id, &endpoints.igdb_image_base) {
            Some(mut media) => {
                media.igdb_lookup_result = label;
                SourceOutcome::Found(media)
            }
            None => bad_payload("game"),
        },
        Ok(None) => not_found("IGDB game not found"),
        Err(error) => error_outcome(&error),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_worker_igdb(
    raw_name: &str,
    override_id: Option<&str>,
    stored_id: Option<&str>,
    known_steam_app_id: Option<&str>,
    candidates: &[NameCandidate],
    online: &OnlineMediaConfig,
    transport: &dyn HttpTransport,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    circuit: &CircuitBreaker,
    endpoints: &ProviderEndpoints,
) -> SourceOutcome {
    if !online.worker_active() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: online media service disabled"),
        };
    }
    let client = WorkerClient::new(
        &online.worker_url,
        &online.install_id,
        transport,
        clock,
        sleep_fn,
        circuit,
    );
    if let Some(id) = override_id.and_then(numeric_id) {
        return fetch_igdb_game(&client, &id, format!("manual override id {id}"), endpoints);
    }
    if let Some(id) = stored_id.and_then(numeric_id) {
        // Non-manual stored ID: accept only if its fetched title matches.
        if let Ok(Some(json)) = client.get_json(&format!("/v1/game/{id}")) {
            if let Some(media) = parse_worker_game(&json, &id, &endpoints.igdb_image_base) {
                if is_title_match(raw_name, &media.title, false) {
                    let mut media = media;
                    media.igdb_lookup_result = format!("stored IGDB id {id}");
                    return SourceOutcome::Found(media);
                }
            }
        }
        // Stale stored ID (mismatch, 404, or transient): try title search.
    }

    let steam = steam_param(known_steam_app_id);
    let mut names: Vec<(String, bool)> = Vec::new();
    for candidate in build_search_queries(raw_name, candidates, 2) {
        let clean = NameCleaner::clean(&candidate.name);
        if clean.len() >= 2 && !names.iter().any(|(n, _)| n == &clean) {
            names.push((clean, candidate.reduced));
        }
    }
    if names.is_empty() {
        return not_found("no usable title for IGDB search");
    }

    for (name, reduced) in &names {
        let query = candidate_query(name, steam.as_deref());
        let json = match client.get_json(&query) {
            Ok(Some(json)) => json,
            Ok(None) => continue,
            Err(error) => return error_outcome(&error),
        };
        let parsed = parse_worker_candidates(&json);
        let Some(picked) = pick_candidate(raw_name, *reduced, steam.is_some(), &parsed) else {
            continue;
        };
        match fetch_igdb_game(
            &client,
            &picked.id,
            format!("matched with '{name}'"),
            endpoints,
        ) {
            found @ SourceOutcome::Found(_) => return found,
            failed => return failed,
        }
    }
    not_found("no IGDB candidate match")
}

fn fetch_sgdb_art(client: &WorkerClient<'_>, id: &str, raw_name: &str) -> SourceOutcome {
    match client.get_json(&format!("/v1/sgdb/art/{id}")) {
        Ok(Some(json)) => match parse_sgdb_art(&json, id) {
            Some(mut media) => {
                if media.title.is_empty() {
                    media.title = raw_name.to_owned();
                }
                SourceOutcome::Found(media)
            }
            None => bad_payload("SGDB art"),
        },
        Ok(None) => not_found("no SteamGridDB art"),
        Err(error) => error_outcome(&error),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_worker_sgdb(
    raw_name: &str,
    override_id: Option<&str>,
    _stored_id: Option<&str>,
    known_steam_app_id: Option<&str>,
    candidates: &[NameCandidate],
    online: &OnlineMediaConfig,
    transport: &dyn HttpTransport,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    circuit: &CircuitBreaker,
) -> SourceOutcome {
    if !online.worker_active() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: online media service disabled"),
        };
    }
    let client = WorkerClient::new(
        &online.worker_url,
        &online.install_id,
        transport,
        clock,
        sleep_fn,
        circuit,
    );
    // Manual override: unconditional trust, straight to art.
    if let Some(id) = override_id.and_then(numeric_id) {
        return fetch_sgdb_art(&client, &id, raw_name);
    }
    // Non-manual stored SGDB IDs have no name on the art endpoint, so confirm
    // via `/v1/sgdb/match` title search first — never serve unvalidated art.
    let steam = steam_param(known_steam_app_id);
    let mut tried = Vec::new();
    for query in build_search_queries(raw_name, candidates, 6) {
        let clean = NameCleaner::clean(&query.name);
        if clean.len() < 2
            || tried
                .iter()
                .any(|q: &String| q.eq_ignore_ascii_case(&clean))
        {
            continue;
        }
        tried.push(clean.clone());
        match client.get_json(&sgdb_match_url(&clean, steam.as_deref())) {
            Ok(Some(json)) => match parse_sgdb_match(&json) {
                Some((id, name)) => {
                    if is_title_match(raw_name, &name, query.reduced) {
                        return fetch_sgdb_art(&client, &id, raw_name);
                    }
                }
                None => return bad_payload("SGDB match"),
            },
            Ok(None) => continue,
            // 429 / network / server failures return immediately (never NotFound).
            Err(error) => return error_outcome(&error),
        }
    }
    not_found("no SteamGridDB match")
}
