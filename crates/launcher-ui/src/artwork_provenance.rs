//! Artwork sidecar provenance rules (Section 1 fix).
//!
//! An image is only used when it has a confident link to the game:
//! 1. explicit user choice (`manual == true`), or
//! 2. verified own-store / own-directory asset provenance recorded by the
//!    current pipeline (`origin` = `own-banner` / `own-store-cache`), or
//! 3. a matched provider ID (`steam:N` / `igdb:N` / `sgdb:N`, N > 0 and != 480)
//!    paired with a real allowlisted provider CDN `sourceUrl` (never empty,
//!    never `provider: "Local"` with no URL).
//!
//! Legacy unprovenanced local sidecars (`provider: "Local"`, empty `sourceUrl`,
//! no `origin`) are rejected on lookup AND purged on startup without deleting
//! original image files.

use crate::artwork_commands::{cache, candidates::steam_url_app_id, thumb::is_landscape_ratio};
use std::path::Path;

pub(crate) fn valid_matched_key_id(match_key: &str) -> bool {
    let Some((prefix, id)) = match_key.trim().split_once(':') else {
        return false;
    };
    if !matches!(prefix, "steam" | "igdb" | "sgdb") {
        return false;
    }
    let digits = id.trim();
    !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && digits.parse::<u64>().is_ok_and(|n| n > 0 && n != 480)
}

pub(crate) fn allowlisted_image_url(url: &str) -> bool {
    crate::artwork_commands::validate_remote_url(url.trim()).is_some()
}

fn trusted_local_origin(origin: &str) -> bool {
    matches!(
        origin,
        "own-banner" | "own-store-cache" | "icon" | "no-icon"
    )
}

pub(crate) fn sidecar_basic_provenance_ok(s: &cache::ArtworkSidecar) -> bool {
    if s.manual {
        return true;
    }
    if trusted_local_origin(&s.origin) {
        return true;
    }
    valid_matched_key_id(&s.match_key) && allowlisted_image_url(&s.source_url)
}

/// Steam URLs in sidecars must not point at an AppID foreign to the game.
/// Non-manual Steam URLs must agree with a `steam:` matchKey when present.
pub(crate) fn sidecar_steam_identity_ok(
    s: &cache::ArtworkSidecar,
    allowed_steam_ids: &[String],
) -> bool {
    let Some(url_app) = steam_url_app_id(&s.source_url) else {
        return true;
    };
    if s.manual {
        return true;
    }
    if let Some(key_id) = s.match_key.strip_prefix("steam:") {
        if key_id.trim() != url_app {
            return false;
        }
    }
    if allowed_steam_ids.is_empty() {
        return true;
    }
    allowed_steam_ids.iter().any(|id| id.trim() == url_app)
}

pub(crate) fn sidecar_provenance_ok(
    s: &cache::ArtworkSidecar,
    allowed_steam_ids: &[String],
) -> bool {
    sidecar_basic_provenance_ok(s) && sidecar_steam_identity_ok(s, allowed_steam_ids)
}

pub(crate) struct PosterSidecarSpec<'a> {
    pub match_key: &'a str,
    pub original_file: &'a str,
    pub provider: &'a str,
    pub source_url: &'a str,
    pub width: u32,
    pub height: u32,
    pub tier: u8,
    pub manual: bool,
    pub origin: &'a str,
    pub logo_file: &'a str,
    pub dominant_color: &'a str,
    pub inherited_from: &'a str,
}

pub(crate) fn write_poster_sidecar(
    dir: &Path,
    stem: &str,
    spec: &PosterSidecarSpec<'_>,
) -> Option<()> {
    if spec.match_key.trim().is_empty() || spec.original_file.is_empty() {
        return None;
    }
    let fetched_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let landscape = spec.width > 0
        && spec.height > 0
        && is_landscape_ratio(spec.width, spec.height)
        && spec.tier < 4;
    let artwork_type = if landscape { "landscape" } else { "portrait" };
    let mut meta = serde_json::json!({
        "version": cache::SIDECAR_VERSION,
        "matchKey": spec.match_key.trim(),
        "originalFile": spec.original_file,
        "provider": spec.provider,
        "sourceUrl": spec.source_url,
        "artworkType": artwork_type,
        "manual": spec.manual,
        "width": spec.width,
        "height": spec.height,
        "tier": spec.tier,
        "origin": spec.origin,
        "fetchedAtUnix": fetched_at,
    });
    if !spec.logo_file.is_empty() {
        meta["logoFile"] = serde_json::json!(spec.logo_file);
    }
    if !spec.dominant_color.is_empty() {
        meta["dominantColor"] = serde_json::json!(spec.dominant_color);
    }
    if !spec.inherited_from.is_empty() {
        meta["inheritedFrom"] = serde_json::json!(spec.inherited_from);
    }
    crate::json_store::write_atomic(
        &dir.join(format!("{stem}.json")),
        meta.to_string().as_bytes(),
    )
    .ok()
}

fn raw_sidecar_unprovenanced(path: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    if value
        .get("manual")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || value.get("provider").and_then(|v| v.as_str()) == Some("Recovered")
    {
        return false;
    }
    let origin = value.get("origin").and_then(|v| v.as_str()).unwrap_or("");
    if trusted_local_origin(origin) {
        return false;
    }
    let source_url = value
        .get("sourceUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let match_key = value.get("matchKey").and_then(|v| v.as_str()).unwrap_or("");
    !(valid_matched_key_id(match_key) && allowlisted_image_url(source_url))
}

/// Non-destructive startup purge of non-manual unprovenanced sidecars.
/// Originals are kept; only the bogus association + derived card thumbs go.
pub(crate) fn purge_unprovenanced_sidecars(data_dir: &Path) -> usize {
    let artwork = data_dir.join("artwork");
    let Ok(entries) = std::fs::read_dir(&artwork) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
            continue;
        };
        if stem.ends_with(".fail") || stem.ends_with(".retry") || stem.ends_with(".poster-retry") {
            continue;
        }
        if !raw_sidecar_unprovenanced(&path) {
            continue;
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(artwork.join(format!("{stem}.fail.json")));
        if let Ok(thumbs) = std::fs::read_dir(artwork.join("thumbnails")) {
            let prefix = format!("{stem}-card-v");
            for t in thumbs.flatten() {
                let name = t.file_name().to_string_lossy().into_owned();
                if name.starts_with(&prefix) {
                    let _ = std::fs::remove_file(t.path());
                }
            }
        }
        removed += 1;
    }
    removed
}
