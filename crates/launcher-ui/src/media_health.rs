//! Read-only media health summary (`--media-health`): counts cached artwork,
//! wide hero assets, retry/backoff records, and whether optional providers
//! are configured (booleans only — never key material or secret-bearing URLs).

use serde_json::{json, Value};
use std::path::Path;

fn count_files(dir: &Path, predicate: impl Fn(&str) -> bool) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry.file_type().map(|t| t.is_file()).unwrap_or(false)
                && predicate(&entry.file_name().to_string_lossy())
        })
        .count()
}

fn hero_retries(hero_dir: &Path) -> Vec<Value> {
    let Ok(entries) = std::fs::read_dir(hero_dir) else {
        return Vec::new();
    };
    let mut items: Vec<Value> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".retry.json") {
                return None;
            }
            let raw = std::fs::read_to_string(entry.path()).ok()?;
            let value: Value = serde_json::from_str(&raw).ok()?;
            Some(json!({
                "stem": name.trim_end_matches(".retry.json"),
                "kind": value.get("kind").cloned().unwrap_or(Value::Null),
                "attempts": value.get("attempts").cloned().unwrap_or(Value::Null),
                "nextAtMs": value.get("nextAtMs").cloned().unwrap_or(Value::Null),
                "longCache": value.get("longCache").cloned().unwrap_or(Value::Null),
            }))
        })
        .collect();
    items.sort_by(|a, b| a["stem"].as_str().cmp(&b["stem"].as_str()));
    items
}

pub(crate) fn health_json_in(data_dir: &Path) -> Value {
    let artwork = data_dir.join("artwork");
    let hero = artwork.join("hero");
    let library_games = std::fs::read_to_string(data_dir.join("library.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| {
            value.as_array().map(|items| items.len()).or_else(|| {
                value
                    .get("games")
                    .and_then(Value::as_array)
                    .map(|items| items.len())
            })
        })
        .unwrap_or(0);
    let settings = crate::launcher_settings::LauncherSettings::load(data_dir);
    let credentials = crate::media_commands::media_credentials::load_media_credentials();
    let retries = hero_retries(&hero);
    let backoff_active = retries
        .iter()
        .filter(|item| item["longCache"] == false)
        .count();
    json!({
        "schema": 1,
        "dataDir": data_dir.to_string_lossy(),
        "libraryGames": library_games,
        "artworkOriginals": count_files(&artwork, |name| {
            !name.ends_with(".json") && !name.starts_with('.')
        }),
        "artworkSidecars": count_files(&artwork, |name| name.ends_with(".json") && !name.ends_with(".fail.json")),
        "cardFailRecords": count_files(&artwork, |name| name.ends_with(".fail.json")),
        "heroCached": count_files(&hero, |name| {
            !name.ends_with(".json") && !name.starts_with('.')
        }),
        "heroRetries": retries,
        "heroBackoffActive": backoff_active,
        "providers": {
            "igdbConfigured": !credentials.igdb_client_id.trim().is_empty()
                && !credentials.igdb_client_secret.trim().is_empty(),
            "steamGridDbConfigured": !credentials.steam_grid_db_api_key.trim().is_empty(),
            "mediaProxyConfigured": !settings.media_proxy_url.trim().is_empty(),
        },
        "wideLadder": [
            "library_hero.jpg",
            "screenshots[0..3].path_full",
            "background_raw",
            "page_bg_generated_v6b.jpg",
            "header.jpg"
        ],
        "portraitLadder": ["library_600x900.jpg", "capsule_616x353.jpg", "header.jpg"],
        "retryPolicy": {
            "backoffMinutes": [2, 5, 15],
            "capMinutes": 60,
            "notFoundLongCache": "24h",
            "rateLimitedOrNetworkLongCache": false
        },
        "note": "Read-only media health summary. Provider fields are booleans; no keys, tokens, or secret-bearing URLs are included."
    })
}

pub(crate) fn health_json() -> Value {
    health_json_in(&crate::launcher_settings::data_dir())
}

#[cfg(test)]
#[path = "media_health_tests.rs"]
mod tests;
