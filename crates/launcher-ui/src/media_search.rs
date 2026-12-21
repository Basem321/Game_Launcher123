use super::{MediaSearchHit, SteamSearchHit};
use crate::media_online::load_online_config;
use radial_core::naming::{NameCandidateGenerator, NameCleaner};
use radial_media::models::{HttpTransport, UreqTransport};
use radial_media::sources::url_encode;
use radial_media::sources::worker_search::{search_igdb, search_sgdb};
use radial_media::time::SystemClock;
use radial_media::worker_client::CircuitBreaker;

pub(super) fn search_steam_matches_sync(query: String) -> Result<Vec<SteamSearchHit>, String> {
    let clean = NameCandidateGenerator::generate(Some(&query), 1)
        .into_iter()
        .next()
        .map(|candidate| candidate.name)
        .unwrap_or_else(|| query.trim().to_owned());
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
        url_encode(&clean)
    );
    let response = UreqTransport
        .get(&url, &[("User-Agent", "RadialLauncher/2.0")])
        .map_err(|error| error.to_string())?;
    if response.status >= 400 {
        return Err(format!("Steam search returned HTTP {}", response.status));
    }
    let root: serde_json::Value =
        serde_json::from_str(&response.body).map_err(|error| error.to_string())?;
    let Some(items) = root.get("items").and_then(serde_json::Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|item| {
            let app_id = item.get("id").and_then(|id| {
                id.as_u64()
                    .map(|id| id.to_string())
                    .or_else(|| id.as_str().map(str::to_owned))
            })?;
            let name = item.get("name")?.as_str()?.to_owned();
            if app_id == "480" || app_id.parse::<u64>().ok().is_none_or(|id| id == 0) {
                return None;
            }
            Some(SteamSearchHit {
                capsule_url: format!(
                    "https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/header.jpg"
                ),
                app_id,
                name,
            })
        })
        .collect())
}

pub(super) fn search_media_matches_sync(
    query: String,
    provider: String,
) -> Result<Vec<MediaSearchHit>, String> {
    let clean = NameCleaner::clean(&query);
    if clean.len() < 2 {
        return Ok(Vec::new());
    }
    match provider.trim().to_ascii_lowercase().as_str() {
        "steam" => search_steam_matches_sync(clean).map(|items| {
            items
                .into_iter()
                .map(|item| MediaSearchHit {
                    id: item.app_id,
                    name: item.name,
                    capsule_url: item.capsule_url,
                })
                .collect()
        }),
        "igdb" => {
            let online = load_online_config();
            let transport = UreqTransport;
            let clock = SystemClock;
            let circuit = CircuitBreaker::global();
            let sleep_fn = |millis: i64| {
                if millis > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(millis as u64));
                }
            };
            search_igdb(&online, &transport, &clock, &sleep_fn, &circuit, &clean).map(|hits| {
                hits.into_iter()
                    .map(|hit| MediaSearchHit {
                        id: hit.id,
                        name: hit.name,
                        capsule_url: String::new(),
                    })
                    .collect()
            })
        }
        "steamgriddb" | "sgdb" => {
            let online = load_online_config();
            let transport = UreqTransport;
            let clock = SystemClock;
            let circuit = CircuitBreaker::global();
            let sleep_fn = |millis: i64| {
                if millis > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(millis as u64));
                }
            };
            search_sgdb(&online, &transport, &clock, &sleep_fn, &circuit, &clean).map(|hits| {
                hits.into_iter()
                    .map(|hit| MediaSearchHit {
                        id: hit.id,
                        name: hit.name,
                        capsule_url: String::new(),
                    })
                    .collect()
            })
        }
        _ => Err("Unknown media match provider".to_owned()),
    }
}
