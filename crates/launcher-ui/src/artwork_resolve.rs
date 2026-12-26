//! Unified card-artwork resolution: ONE backend pipeline for
//! every source (manual/local override -> resolver media ->
//! verified cache -> Steam -> SteamGridDB), always ending in the
//! normalized derivative. The frontend never sends URLs or paths
//! and never renders an original directly in a card.
//!
//! Security: local candidates must canonicalize under trusted
//! roots (app data dir, Documents/Game Groups/Art). Remote
//! candidates are downloaded only over HTTPS from allowlisted
//! provider CDN hosts, with manual redirect re-validation, no
//! credentials in URLs, size caps, and magic-byte validation.
//! Sidecars store query/fragment-stripped URLs - never
//! secret-bearing URLs.

use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

#[path = "artwork_download.rs"]
mod download;

#[cfg(test)]
pub(crate) use download::is_remote_candidate;
pub(crate) use download::validate_remote_image_url;
pub(crate) use download::{safe_download_image_classified, RemoteFailure};

#[cfg(test)]
pub(crate) use super::candidates::thumb_from_local_candidates;
#[cfg(test)]
pub(crate) use super::pick::cached_derivative;

/// Resolver candidates in the established frontend precedence:
/// Cover, then Poster, then LocalHero. Empty values skipped.
#[cfg(test)]
pub(crate) fn ordered_resolver_candidates(
    media: &radial_media::models::MediaResult,
) -> Vec<(&'static str, String)> {
    [
        ("Resolver", media.cover_url.clone()),
        ("Resolver", media.poster_url.clone()),
        ("Resolver", media.local_hero_path.clone()),
    ]
    .into_iter()
    .filter(|(_, value)| !value.trim().is_empty())
    .collect()
}

/// Remote-candidate pass: download (injected for tests; the
/// command passes `safe_download_image_classified`), persist as a
/// content-addressed original + authoritative sidecar, normalize.
#[cfg(test)]
pub(crate) fn artwork_from_remote_candidate(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source_label: &str,
    url: &str,
    download: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<String> {
    let bytes = download(url)?;
    super::pick::persist_picked(
        dir,
        stem,
        match_key,
        source_label,
        url,
        &bytes,
        false,
        super::cache::SIDECAR_VERSION,
    )
}

/// Ordered remote candidates: portrait/box covers (`cover_url`, Steam
/// `library_capsule`/`library_600x900`/`capsule_616x353`, SGDB) before wide
/// banners (`poster_url`, `header.jpg`). Shape is verified on downloaded bytes.
#[cfg(test)]
pub(crate) fn prioritized_remote_attempts(
    media: &radial_media::models::MediaResult,
    effective_app_id: &str,
    sgdb_grid: Option<String>,
) -> Vec<(&'static str, String)> {
    prioritized_remote_attempts_with_browse(media, effective_app_id, sgdb_grid, None)
}

#[cfg(test)]
fn prioritized_remote_attempts_with_browse(
    media: &radial_media::models::MediaResult,
    effective_app_id: &str,
    sgdb_grid: Option<String>,
    browse_assets: Option<&radial_media::steam_queue::SteamBrowseAssets>,
) -> Vec<(&'static str, String)> {
    let mut attempts: Vec<(&'static str, String)> = Vec::new();
    let cover = media.cover_url.trim();
    if is_remote_candidate(cover) {
        if cover.contains("/t_cover_big/") {
            attempts.push((
                "Resolver",
                cover.replacen("/t_cover_big/", "/t_cover_big_2x/", 1),
            ));
        }
        attempts.push(("Resolver", cover.to_owned()));
    }
    for candidate in &media.portrait_candidates {
        let url = candidate.url.trim();
        if is_remote_candidate(url) && !attempts.iter().any(|(_, existing)| existing == url) {
            attempts.push(("Resolver", url.to_owned()));
        }
    }
    // True portrait covers first (hashed Steam library_capsule, legacy
    // library_600x900, SGDB grids), then landscape capsules, then header.jpg.
    let steam_ladder =
        crate::artwork_ladder::steam_portrait_ladder_with_assets(effective_app_id, browse_assets);
    for (_, url) in &steam_ladder {
        if (url.contains("/library_capsule") || url.ends_with("/library_600x900.jpg"))
            && !attempts.iter().any(|(_, e)| e == url)
        {
            attempts.push(("Steam", url.clone()));
        }
    }
    if let Some(url) = sgdb_grid {
        attempts.push(("SteamGridDB", url));
    }
    for (_, url) in steam_ladder {
        if !url.ends_with("/header.jpg") && !attempts.iter().any(|(_, e)| e == &url) {
            attempts.push(("Steam", url));
        }
    }
    for raw in [&media.poster_url, &media.hero_url, &media.local_hero_path] {
        let trimmed = raw.trim();
        if is_remote_candidate(trimmed) && !attempts.iter().any(|(_, u)| u == trimmed) {
            attempts.push(("Resolver", trimmed.to_owned()));
        }
    }
    if let Some(url) = super::steam_header_url(effective_app_id) {
        if !attempts.iter().any(|(_, u)| u == &url) {
            attempts.push(("Steam", url));
        }
    }
    attempts
}

/// Unified production card resolution: runs the single 6-tier poster pipeline.
pub(super) fn resolve_card_artwork(
    dir: &Path,
    stem: &str,
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
    upgrade: bool,
    recheck: bool,
) -> Result<crate::artwork_poster_builders::PosterResult, String> {
    crate::artwork_poster_glue::resolve_card_poster_production(
        dir,
        stem,
        unique_id,
        name,
        steam_app_id,
        upgrade,
        recheck,
    )
}

#[cfg(test)]
#[path = "artwork_resolve_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "artwork_pick_tests.rs"]
mod pick_tests;

#[cfg(test)]
#[path = "artwork_pick_cache_tests.rs"]
mod pick_cache_tests;

#[cfg(test)]
#[path = "artwork_legacy_tests.rs"]
mod legacy_tests;
