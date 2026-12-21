//! IGDB/SteamGridDB resolution through the media Worker (public URL + install id only).

use super::endpoints::ProviderEndpoints;
use super::{is_title_match, url_encode, SourceOutcome};
use crate::failure_cache::MediaFailureKind;
use crate::models::HttpTransport;
use crate::online::OnlineMediaConfig;
use crate::time::Clock;
use crate::worker_client::{CircuitBreaker, WorkerClient, WorkerError, WorkerErrorKind};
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
    let (kind, reason) = (error.failure_kind(), error.reason.clone());
    SourceOutcome::Failed { kind, reason }
}

fn candidate_query(candidate: &str, steam: Option<&str>) -> String {
    let mut path = format!("/v1/match?title={}", url_encode(candidate.trim()));
    if let Some(steam) = steam {
        path.push_str(&format!("&steam={steam}"));
    }
    path
}

/// Apply the existing similarity gate to Worker candidates. An exact Steam
/// AppID match (score 1) bypasses the title gate; everything else must pass
/// `is_title_match` against the candidate name that produced it.
fn pick_candidate(
    candidate_name: &str,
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
        .filter(|c| is_title_match(candidate_name, &c.name, reduced))
        .max_by(|a, b| a.score.total_cmp(&b.score))
        .cloned()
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
    let steam = steam_param(known_steam_app_id);
    let manual = override_id.and_then(numeric_id);
    let stored = stored_id.and_then(numeric_id);
    let direct = manual.clone().or_else(|| stored.clone());
    if let Some(id) = direct {
        match client.get_json(&format!("/v1/game/{id}")) {
            Ok(Some(json)) => {
                return match parse_worker_game(&json, &id, &endpoints.igdb_image_base) {
                    Some(mut media) => {
                        media.igdb_lookup_result = if manual.is_some() {
                            format!("manual override id {id}")
                        } else {
                            format!("stored IGDB id {id}")
                        };
                        SourceOutcome::Found(media)
                    }
                    None => SourceOutcome::Failed {
                        kind: MediaFailureKind::Network,
                        reason: String::from("media service returned an invalid game payload"),
                    },
                };
            }
            Ok(None) if manual.is_some() => {
                return SourceOutcome::Failed {
                    kind: MediaFailureKind::NotFound,
                    reason: String::from("IGDB game not found"),
                };
            }
            Ok(None) => {} // stale stored id: fall through to search
            Err(error) => return error_outcome(&error),
        }
    }

    let mut names: Vec<(String, bool)> = Vec::new();
    for candidate in candidates.iter().take(2) {
        let clean = NameCleaner::clean(&candidate.name);
        if clean.len() >= 2 && !names.iter().any(|(n, _)| n == &clean) {
            names.push((clean, candidate.reduced));
        }
    }
    if names.is_empty() {
        let clean = NameCleaner::clean(raw_name);
        if clean.len() >= 2 {
            names.push((clean, false));
        }
    }
    if names.is_empty() {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("no usable title for IGDB search"),
        };
    }

    let mut first_error: Option<WorkerError> = None;
    for (name, reduced) in &names {
        let query = candidate_query(name, steam.as_deref());
        match client.get_json(&query) {
            Ok(Some(json)) => {
                let parsed = parse_worker_candidates(&json);
                let Some(picked) = pick_candidate(name, *reduced, steam.is_some(), &parsed) else {
                    continue;
                };
                match client.get_json(&format!("/v1/game/{}", picked.id)) {
                    Ok(Some(game_json)) => {
                        if let Some(mut media) =
                            parse_worker_game(&game_json, &picked.id, &endpoints.igdb_image_base)
                        {
                            media.igdb_lookup_result = format!("matched with '{name}'");
                            return SourceOutcome::Found(media);
                        }
                        return SourceOutcome::Failed {
                            kind: MediaFailureKind::Network,
                            reason: String::from("media service returned an invalid game payload"),
                        };
                    }
                    Ok(None) => continue,
                    Err(error) => return error_outcome(&error),
                }
            }
            Ok(None) => continue,
            Err(error) => {
                if error.kind == WorkerErrorKind::CircuitOpen {
                    return error_outcome(&error);
                }
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    match first_error {
        Some(error) => error_outcome(&error),
        None => SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("no IGDB candidate match"),
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_worker_sgdb(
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
    let steam = steam_param(known_steam_app_id);
    let mut game_id = override_id
        .and_then(numeric_id)
        .or_else(|| stored_id.and_then(numeric_id));
    if game_id.is_none() {
        let Some(candidate) = candidates.first() else {
            return SourceOutcome::Failed {
                kind: MediaFailureKind::NotFound,
                reason: String::from("no usable title for SteamGridDB search"),
            };
        };
        let clean = NameCleaner::clean(&candidate.name);
        if clean.len() < 2 {
            return SourceOutcome::Failed {
                kind: MediaFailureKind::NotFound,
                reason: String::from("no usable title for SteamGridDB search"),
            };
        }
        let mut path = format!("/v1/sgdb/match?title={}", url_encode(&clean));
        if let Some(steam) = steam.as_deref() {
            path.push_str(&format!("&steam={steam}"));
        }
        match client.get_json(&path) {
            Ok(Some(json)) => match parse_sgdb_match(&json) {
                Some((id, name)) => {
                    let steam_ok = steam.is_some();
                    if !steam_ok && !is_title_match(&candidate.name, &name, candidate.reduced) {
                        return SourceOutcome::Failed {
                            kind: MediaFailureKind::NotFound,
                            reason: String::from("no SteamGridDB match"),
                        };
                    }
                    game_id = Some(id);
                }
                None => {
                    return SourceOutcome::Failed {
                        kind: MediaFailureKind::Network,
                        reason: String::from("media service returned an invalid SGDB payload"),
                    };
                }
            },
            Ok(None) => {
                return SourceOutcome::Failed {
                    kind: MediaFailureKind::NotFound,
                    reason: String::from("no SteamGridDB match"),
                };
            }
            Err(error) => return error_outcome(&error),
        }
    }
    let Some(id) = game_id else {
        return SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("no SteamGridDB match"),
        };
    };
    match client.get_json(&format!("/v1/sgdb/art/{id}")) {
        Ok(Some(json)) => match parse_sgdb_art(&json, &id) {
            Some(mut media) => {
                if media.title.is_empty() {
                    media.title = raw_name.to_owned();
                }
                SourceOutcome::Found(media)
            }
            None => SourceOutcome::Failed {
                kind: MediaFailureKind::Network,
                reason: String::from("media service returned an invalid SGDB art payload"),
            },
        },
        Ok(None) => SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            reason: String::from("no SteamGridDB art"),
        },
        Err(error) => error_outcome(&error),
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
