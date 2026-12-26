//! Stable artwork identity (split from `artwork_cache` for line limits).

use std::path::Path;

/// Explicit Fix Match identity stored in `overrides.json`, if any.
pub(crate) fn override_match_key_in(root: &Path, unique_id: &str) -> Option<String> {
    let path = root.join("overrides.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let parsed: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let entry = parsed.get(unique_id.trim())?;
    if let Some(app_id) = entry.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(format!("steam:{app_id}"));
    }
    let object = entry.as_object()?;
    for (field, prefix) in [
        ("AppId", "steam"),
        ("IgdbGameId", "igdb"),
        ("SteamGridDbGameId", "sgdb"),
    ] {
        if let Some(id) = object
            .get(field)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(format!("{prefix}:{id}"));
        }
    }
    None
}

/// Stable identity of the artwork a game SHOULD have now. Explicit
/// Fix Match wins; otherwise the resolver's matched ids; otherwise
/// the incoming Steam AppID; otherwise the strict title.
pub(crate) fn match_key_for(
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
    media: &radial_media::models::MediaResult,
) -> String {
    if let Some(key) = override_match_key_in(&crate::launcher_settings::data_dir(), unique_id) {
        return key;
    }
    for (prefix, id) in [
        ("steam", media.app_id.trim()),
        ("igdb", media.igdb_game_id.trim()),
        ("sgdb", media.steam_grid_db_game_id.trim()),
        ("steam", steam_app_id.trim()),
    ] {
        if !id.is_empty() {
            return format!("{prefix}:{id}");
        }
    }
    format!("name:{}", super::sgdb::strict_title_key(name))
}

/// Repair an erroneous `manual` flag written by an ID-only Fix Match:
/// clear it, and make landscape entries legacy (v2) so they are rechecked
/// once for that game's portrait cover.
#[cfg(test)]
pub(crate) fn repair_manual_sidecar(dir: &Path, stem: &str, match_key: &str) -> bool {
    let Some(sidecar) = super::cache::read_sidecar(dir, stem) else {
        return false;
    };
    if sidecar.match_key != match_key || !sidecar.manual {
        return false;
    }
    let Some(mut value) = super::cache::read_json(dir, stem) else {
        return false;
    };
    let version = if sidecar.is_landscape {
        2
    } else {
        super::cache::SIDECAR_VERSION
    };
    value["version"] = serde_json::json!(version);
    value["manual"] = serde_json::json!(false);
    if sidecar.is_landscape {
        value["artworkType"] = serde_json::json!("landscape");
    }
    super::cache::write_atomic(
        &super::cache::sidecar_path(dir, stem),
        value.to_string().as_bytes(),
    )
    .is_some()
}
