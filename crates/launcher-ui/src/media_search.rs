use super::{load_media_credentials, MediaSearchHit, SteamSearchHit};
use radial_core::naming::{NameCandidateGenerator, NameCleaner};
use radial_media::models::{HttpTransport, UreqTransport};
use radial_media::sources::igdb::IgdbClientState;
use radial_media::sources::url_encode;
use radial_media::time::SystemClock;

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
        "igdb" => search_igdb_matches(&clean),
        "steamgriddb" | "sgdb" => search_sgdb_matches(&clean),
        _ => Err("Unknown media match provider".to_owned()),
    }
}

pub(super) fn search_igdb_matches(query: &str) -> Result<Vec<MediaSearchHit>, String> {
    let credentials = load_media_credentials();
    if credentials.igdb_client_id.trim().is_empty()
        || credentials.igdb_client_secret.trim().is_empty()
    {
        return Err("IGDB credentials are not configured".to_owned());
    }

    // BUG-102: escape backslashes too (a trailing \" previously broke
    // out of the Apicalypse quoted string) — reuse the crate escaper.
    let escaped = radial_media::sources::igdb::escape_igdb_query(query);
    let body = format!("search \"{escaped}\";\nfields name;\nlimit 10;");
    let clock = SystemClock;
    let transport = UreqTransport;
    let mut state = IgdbClientState::default();
    let token = state
        .ensure_token(
            &credentials.igdb_client_id,
            &credentials.igdb_client_secret,
            &clock,
            &transport,
        )
        .map_err(|(_, message)| message)?;
    let delay = |millis: i64| {
        if millis > 0 {
            std::thread::sleep(std::time::Duration::from_millis(millis as u64));
        }
    };
    let response = state
        .post_with_rate_limit(
            "https://api.igdb.com/v4/games",
            &body,
            &credentials.igdb_client_id,
            &token,
            &clock,
            &delay,
            &transport,
        )
        .map_err(|(_, message)| message)?;
    if response.status >= 400 {
        return Err(format!("IGDB search returned HTTP {}", response.status));
    }
    let root: serde_json::Value =
        serde_json::from_str(&response.body).map_err(|error| error.to_string())?;
    Ok(root
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let id = item.get("id").and_then(|value| {
                value
                    .as_u64()
                    .map(|id| id.to_string())
                    .or_else(|| value.as_str().map(str::to_owned))
            })?;
            let name = item.get("name")?.as_str()?.to_owned();
            (!id.is_empty() && !name.trim().is_empty()).then_some(MediaSearchHit {
                id,
                name,
                capsule_url: String::new(),
            })
        })
        .collect())
}

pub(super) fn search_sgdb_matches(query: &str) -> Result<Vec<MediaSearchHit>, String> {
    let key = load_media_credentials().steam_grid_db_api_key;
    if key.trim().is_empty() {
        return Err("SteamGridDB credentials are not configured".to_owned());
    }
    let url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        url_encode(query)
    );
    let authorization = format!("Bearer {}", key.trim());
    let response = UreqTransport
        .get(&url, &[("Authorization", authorization.as_str())])
        .map_err(|error| error.to_string())?;
    if response.status >= 400 {
        return Err(format!(
            "SteamGridDB search returned HTTP {}",
            response.status
        ));
    }
    let root: serde_json::Value =
        serde_json::from_str(&response.body).map_err(|error| error.to_string())?;
    let Some(items) = root.get("data").and_then(serde_json::Value::as_array) else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(|value| {
                value
                    .as_u64()
                    .map(|id| id.to_string())
                    .or_else(|| value.as_str().map(str::to_owned))
            })?;
            let name = item.get("name")?.as_str()?.to_owned();
            (id.parse::<u64>().is_ok_and(|id| id > 0) && !name.trim().is_empty()).then_some(
                MediaSearchHit {
                    id,
                    name,
                    capsule_url: String::new(),
                },
            )
        })
        .collect())
}
