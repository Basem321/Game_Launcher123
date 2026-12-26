use super::endpoints::ProviderEndpoints;
use super::{
    build_search_queries, classify_http_status, is_title_match, url_encode, SourceOutcome,
};
use crate::failure_cache::MediaFailureKind;
use crate::models::HttpTransport;
use crate::steam_queue::SteamRequestQueue;
use crate::time::{Clock, SystemClock};
use radial_core::naming::{NameCandidate, TitleSanity};
use serde_json::Value;

#[path = "steam_assets.rs"]
mod steam_assets;

fn noop_sleep(_: i64) {}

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
    resolve_steam_queued(
        raw_name,
        known_app_id,
        candidates,
        transport,
        endpoints,
        SteamRequestQueue::global(),
        &SystemClock,
        &noop_sleep,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_steam_queued(
    raw_name: &str,
    known_app_id: Option<&str>,
    candidates: &[NameCandidate],
    transport: &dyn HttpTransport,
    endpoints: &ProviderEndpoints,
    queue: &SteamRequestQueue,
    clock: &dyn Clock,
    sleep_fn: &dyn Fn(i64),
) -> SourceOutcome {
    let known_numeric = known_app_id
        .map(str::trim)
        .and_then(|id| id.parse::<u64>().ok())
        .filter(|id| *id > 0 && *id != 480)
        .map(|id| id.to_string());
    if let Some(app_id) = known_numeric.as_deref() {
        match steam_assets::fetch_app_details(
            app_id, raw_name, transport, endpoints, queue, clock, sleep_fn,
        ) {
            found @ SourceOutcome::Found(_) => return found,
            SourceOutcome::Failed {
                kind: MediaFailureKind::NotFound,
                ..
            } => {}
            other => return other,
        }
    }

    if !TitleSanity::is_sane_name(Some(raw_name)) && candidates.is_empty() {
        return SourceOutcome::Skipped {
            reason: String::from("skipped: unsane title"),
        };
    }

    let mut first_failure: Option<SourceOutcome> = None;
    for candidate in build_search_queries(raw_name, candidates, 6) {
        if !TitleSanity::is_sane_name(Some(&candidate.name)) {
            continue;
        }
        let url = format!(
            "{}/api/storesearch/?term={}&l=english&cc=US",
            endpoints.steam_store_base.trim_end_matches('/'),
            url_encode(&candidate.name)
        );
        let resp = match queue.get(&url, transport, clock, sleep_fn) {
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
            if is_title_match(raw_name, store_name, candidate.reduced) {
                return steam_assets::fetch_app_details(
                    &app_id, raw_name, transport, endpoints, queue, clock, sleep_fn,
                );
            }
        }
    }

    first_failure.unwrap_or(SourceOutcome::Failed {
        kind: MediaFailureKind::NotFound,
        reason: String::from("no verified store result"),
    })
}
