//! SteamGridDB Worker payload parsing (host allowlist + bounded candidates).

use crate::models::{GameMediaImageCandidate, MediaResult};
use crate::worker_parse::{bounded_text, numeric_id, schema_ok};
use serde_json::Value;

/// Only documented SteamGridDB image hosts over HTTPS are accepted.
pub fn allowed_sgdb_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 500
        || trimmed
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '@')
    {
        return None;
    }
    let rest = trimmed.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    if host != "cdn.steamgriddb.com" && host != "cdn2.steamgriddb.com" {
        return None;
    }
    if path.is_empty() {
        return None;
    }
    Some(format!("https://{host}/{path}"))
}

pub fn parse_sgdb_match(value: &Value) -> Option<(String, String)> {
    if !schema_ok(value) {
        return None;
    }
    let game_id = numeric_id(value.get("gameId"))?;
    let name = bounded_text(value.get("name"), 200);
    Some((game_id, name))
}

fn parse_sgdb_items(
    value: &Value,
    field: &str,
    portrait: bool,
    out: &mut Vec<GameMediaImageCandidate>,
) {
    let Some(items) = value.get(field).and_then(Value::as_array) else {
        return;
    };
    for item in items.iter().take(8) {
        let Some(url) = item
            .get("url")
            .and_then(Value::as_str)
            .and_then(allowed_sgdb_url)
        else {
            continue;
        };
        if out.iter().any(|existing| existing.url == url) {
            continue;
        }
        let width = item.get("width").and_then(Value::as_i64).unwrap_or(0);
        let height = item.get("height").and_then(Value::as_i64).unwrap_or(0);
        if !(1..=100_000).contains(&width) || !(1..=100_000).contains(&height) {
            continue;
        }
        let width = width as i32;
        let height = height as i32;
        let wide_ok = width >= 1280 && height > 0 && (f64::from(width) / f64::from(height)) >= 1.3;
        let portrait_ok = height > width && width >= 200 && height >= 300;
        if (portrait && !portrait_ok) || (!portrait && !wide_ok) {
            continue;
        }
        let score = item
            .get("score")
            .and_then(Value::as_f64)
            .filter(|s| s.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 10.0);
        out.push(GameMediaImageCandidate {
            url,
            source: String::from("SteamGridDB"),
            is_panoramic_fallback: false,
            width,
            height,
            score,
        });
    }
}

/// Parse `/v1/sgdb/art/{id}` into an artwork-only MediaResult.
pub fn parse_sgdb_art(value: &Value, requested_id: &str) -> Option<MediaResult> {
    if !schema_ok(value) {
        return None;
    }
    let game_id = numeric_id(value.get("gameId"))?;
    if game_id != requested_id {
        return None;
    }
    let mut heroes = Vec::new();
    let mut grids = Vec::new();
    parse_sgdb_items(value, "heroes", false, &mut heroes);
    parse_sgdb_items(value, "grids", true, &mut grids);
    heroes.truncate(8);
    grids.truncate(8);
    let logo_url = value
        .get("logos")
        .and_then(Value::as_array)
        .and_then(|logos| {
            logos.iter().take(8).find_map(|item| {
                item.get("url")
                    .and_then(Value::as_str)
                    .and_then(allowed_sgdb_url)
            })
        })
        .unwrap_or_default();
    if heroes.is_empty() && grids.is_empty() && logo_url.is_empty() {
        return None;
    }
    Some(MediaResult {
        source: String::from("SteamGridDB"),
        steam_grid_db_game_id: game_id,
        logo_url,
        image_source: String::from("SteamGridDB"),
        video_source: String::from("none"),
        steam_grid_db_lookup_result: String::from("online art"),
        background_candidates: heroes,
        portrait_candidates: grids,
        ..Default::default()
    })
}
