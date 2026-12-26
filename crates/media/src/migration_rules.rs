//! Pure helpers for non-destructive migration v10 identity inference and
//! wrong-match plausibility checks. Manual/override keys are handled by caller.

use crate::migration::is_plausible_previous;
use crate::models::MediaResult;
use radial_core::naming::{is_own_app_name, titles_match_full};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub fn library_identity_map(data_dir: &Path) -> HashMap<String, (String, Option<String>)> {
    let mut out = HashMap::new();
    let Ok(raw) = fs::read_to_string(data_dir.join("library.json")) else {
        return out;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}'))
    else {
        return out;
    };
    let games = value
        .as_array()
        .or_else(|| value.get("games").and_then(|g| g.as_array()));
    let Some(games) = games else { return out };
    for game in games {
        let uid = game.get("UniqueId").and_then(|v| v.as_str()).unwrap_or("");
        let name = game.get("Name").and_then(|v| v.as_str()).unwrap_or("");
        let app = game
            .get("SteamAppId")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "480")
            .map(str::to_owned);
        if !uid.trim().is_empty() && !name.trim().is_empty() {
            out.insert(uid.trim().to_ascii_lowercase(), (name.to_owned(), app));
        }
    }
    out
}

/// Infer `(effective_name, known_steam_app_id)` for a `cache.json` key from
/// `library.json` first, then from `<Source>_<name>` or `Steam_<appid>` shape.
pub fn inferred_identity(
    key: &str,
    map: &HashMap<String, (String, Option<String>)>,
) -> (String, Option<String>) {
    if let Some((name, app)) = map.get(&key.trim().to_ascii_lowercase()) {
        return (name.clone(), app.clone());
    }
    let parts = key.split_once('_');
    let prefix = parts.as_ref().map(|(p, _)| *p).unwrap_or("");
    let rest = parts.map_or(key, |(_, r)| r).trim();
    if prefix.eq_ignore_ascii_case("steam")
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        return (String::new(), Some(rest.to_owned()));
    }
    if rest.len() >= 2 {
        return (rest.to_owned(), None);
    }
    (String::new(), None)
}

pub fn cache_key_is_own_launcher(key: &str, title: &str) -> bool {
    if is_own_app_name(title) {
        return true;
    }
    let suffix = key.split_once('_').map(|(_, r)| r).unwrap_or(key);
    is_own_app_name(suffix)
}

/// Non-local, non-empty-title cache entries must pass full title plausibility
/// against the game's effective name, or exact verified Steam AppID equality.
pub fn migration_cache_entry_ok(
    eff_name: &str,
    known_app: Option<&str>,
    entry: &MediaResult,
) -> bool {
    if entry.source.eq_ignore_ascii_case("Local") || entry.title.trim().is_empty() {
        return true;
    }
    if titles_match_full(eff_name, &entry.title, false) {
        return true;
    }
    if is_plausible_previous(eff_name, known_app, entry) {
        return true;
    }
    if eff_name.trim().is_empty() {
        return known_app
            .is_none_or(|app| entry.app_id.trim().is_empty() || entry.app_id.trim() == app);
    }
    known_app.is_some_and(|app| !app.is_empty() && app != "480" && entry.app_id.trim() == app)
}
