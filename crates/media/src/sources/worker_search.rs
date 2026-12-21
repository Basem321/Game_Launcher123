//! Fix Match search helpers through the online media service Worker.
//! No client keys exist: the Worker holds all provider credentials.

use crate::models::HttpTransport;
use crate::online::OnlineMediaConfig;
use crate::sources::url_encode;
use crate::time::Clock;
use crate::worker_client::{CircuitBreaker, WorkerClient, WorkerError, WorkerErrorKind};
use crate::worker_parse::parse_worker_candidates;
use crate::worker_parse_sgdb::parse_sgdb_match;
use radial_core::naming::NameCleaner;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerSearchHit {
    pub id: String,
    pub name: String,
}

fn require_online(online: &OnlineMediaConfig) -> Result<(), String> {
    if online.worker_active() {
        Ok(())
    } else {
        Err(String::from("Online media service is not configured"))
    }
}

fn error_message(error: &WorkerError) -> String {
    match error.kind {
        WorkerErrorKind::CircuitOpen => {
            String::from("Online media service is temporarily paused after repeated failures")
        }
        WorkerErrorKind::RateLimited => {
            String::from("Online media service is rate limited; try again shortly")
        }
        _ => String::from("Online media service is unavailable"),
    }
}

/// IGDB title candidates for the Fix Match dialog (`/v1/match`).
#[allow(clippy::too_many_arguments)]
pub fn search_igdb(
    online: &OnlineMediaConfig,
    transport: &dyn HttpTransport,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    circuit: &CircuitBreaker,
    query: &str,
) -> Result<Vec<WorkerSearchHit>, String> {
    require_online(online)?;
    let clean = NameCleaner::clean(query);
    if clean.len() < 2 {
        return Ok(Vec::new());
    }
    let client = WorkerClient::new(
        &online.worker_url,
        &online.install_id,
        transport,
        clock,
        sleep_fn,
        circuit,
    );
    let path = format!("/v1/match?title={}", url_encode(&clean));
    match client.get_json(&path) {
        Ok(Some(json)) => Ok(parse_worker_candidates(&json)
            .into_iter()
            .map(|candidate| WorkerSearchHit {
                id: candidate.id,
                name: candidate.name,
            })
            .collect()),
        Ok(None) => Ok(Vec::new()),
        Err(error) => Err(error_message(&error)),
    }
}

/// SteamGridDB exact match for the Fix Match dialog (`/v1/sgdb/match`).
#[allow(clippy::too_many_arguments)]
pub fn search_sgdb(
    online: &OnlineMediaConfig,
    transport: &dyn HttpTransport,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
    circuit: &CircuitBreaker,
    query: &str,
) -> Result<Vec<WorkerSearchHit>, String> {
    require_online(online)?;
    let clean = NameCleaner::clean(query);
    if clean.len() < 2 {
        return Ok(Vec::new());
    }
    let client = WorkerClient::new(
        &online.worker_url,
        &online.install_id,
        transport,
        clock,
        sleep_fn,
        circuit,
    );
    let path = format!("/v1/sgdb/match?title={}", url_encode(&clean));
    match client.get_json(&path) {
        Ok(Some(json)) => Ok(parse_sgdb_match(&json)
            .map(|(id, name)| WorkerSearchHit { id, name })
            .into_iter()
            .collect()),
        Ok(None) => Ok(Vec::new()),
        Err(error) => Err(error_message(&error)),
    }
}
