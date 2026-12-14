//! SteamGridDB API v2 client for card artwork (extracted from
//! artwork_commands.rs to respect the 300-line file limit).
//! Identity gate: strict normalized-title equality only —
//! edition/remaster variants and ambiguous duplicates never match.

use super::agent;
use std::io::Read;

fn response_json(resp: ureq::Response) -> Option<serde_json::Value> {
    let mut text = String::new();
    resp.into_reader()
        .take(2 * 1024 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    serde_json::from_str(&text).ok()
}

fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Pick the best SteamGridDB grid: portrait near 2:3 first, then the
/// largest area; score (community rating) only breaks near-ties.
pub(crate) fn select_grid_url(candidates: &[(String, i64, i64, f64)]) -> Option<String> {
    let portrait_ratio = |w: i64, h: i64| -> f64 {
        if w <= 0 || h <= 0 || h <= w {
            return f64::MAX;
        }
        ((2.0 / 3.0) - (w as f64 / h as f64)).abs()
    };
    candidates
        .iter()
        .filter(|(_, w, h, _)| *h > *w && *w >= 200 && *h >= 300)
        .max_by(|a, b| {
            portrait_ratio(b.1, b.2)
                .total_cmp(&portrait_ratio(a.1, a.2))
                .then_with(|| {
                    (a.1 * a.2)
                        .cmp(&(b.1 * b.2))
                        .then_with(|| a.3.total_cmp(&b.3))
                })
        })
        .map(|(url, _, _, _)| url.clone())
}

/// Strict title identity for artwork matching: lowercase
/// alphanumeric words only. Unlike the resolver's `NameNormalizer`,
/// edition/remaster words are NOT stripped, so "Game X" and
/// "Game X Remastered" never match each other here.
pub(crate) fn strict_title_key(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The single SteamGridDB id whose name strictly matches `title`.
/// Zero matches (unknown/similar-but-different) or several distinct
/// ids (ambiguous) both yield None â€” wrong artwork is never risked.
pub(crate) fn unique_strict_match_id(results: &[(String, u64)], title: &str) -> Option<u64> {
    let key = strict_title_key(title);
    if key.is_empty() {
        return None;
    }
    let mut found: Option<u64> = None;
    for (name, id) in results {
        if strict_title_key(name) == key {
            match found {
                None => found = Some(*id),
                Some(existing) if existing != *id => return None,
                _ => {}
            }
        }
    }
    found
}

pub(super) fn sgdb_grid_url_for_id(game_id: u64, api_key: &str) -> Option<String> {
    let auth = format!("Bearer {}", api_key.trim());
    let grids_url = format!("https://www.steamgriddb.com/api/v2/grids/game/{game_id}");
    let resp = agent()
        .get(&grids_url)
        .set("Authorization", &auth)
        .call()
        .ok()?;
    if resp.status() != 200 {
        return None;
    }
    let body = response_json(resp)?;
    let data = body.get("data")?.as_array()?;
    let candidates: Vec<(String, i64, i64, f64)> = data
        .iter()
        .filter_map(|item| {
            Some((
                item.get("url")?.as_str()?.to_owned(),
                item.get("width")?.as_i64()?,
                item.get("height")?.as_i64()?,
                item.get("score")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0),
            ))
        })
        .collect();
    select_grid_url(&candidates)
}

pub(super) fn sgdb_grid_url(title: &str, api_key: &str) -> Option<String> {
    let auth = format!("Bearer {}", api_key.trim());
    let search_url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        url_encode(title)
    );
    let resp = agent()
        .get(&search_url)
        .set("Authorization", &auth)
        .call()
        .ok()?;
    if resp.status() != 200 {
        return None;
    }
    let body = response_json(resp)?;
    let results = body.get("data")?.as_array()?;
    // Identity gate: only one unambiguous strict-title match earns
    // a grids request. Similar-but-different titles (including
    // edition/remaster variants) and ambiguous duplicates fail.
    let candidates: Vec<(String, u64)> = results
        .iter()
        .filter_map(|item| {
            Some((
                item.get("name")?.as_str()?.to_owned(),
                item.get("id")?.as_u64()?,
            ))
        })
        .collect();
    let game_id = unique_strict_match_id(&candidates, title)?;
    sgdb_grid_url_for_id(game_id, api_key)
}
