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

use std::path::{Path, PathBuf};

#[path = "artwork_download.rs"]
mod download;

#[cfg(test)]
pub(crate) use download::validate_remote_image_url;
pub(crate) use download::{is_remote_candidate, safe_download_image_classified, RemoteFailure};

#[cfg(test)]
pub(crate) use super::candidates::thumb_from_local_candidates;
#[cfg(test)]
pub(crate) use super::pick::cached_derivative;

/// Resolver candidates in the established frontend precedence:
/// Cover, then Poster, then LocalHero. Empty values skipped.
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

fn remove_fail_record_locked(dir: &Path, stem: &str) {
    let _lock = super::lock_artwork_config();
    let _ = std::fs::remove_file(dir.join(format!("{stem}.fail.json")));
}

/// Ordered remote candidates: portrait/box covers (`cover_url`, Steam
/// `library_600x900`/`capsule_616x353`, SGDB) before wide banners
/// (`poster_url`, `header.jpg`). Shape is verified on downloaded bytes.
pub(crate) fn prioritized_remote_attempts(
    media: &radial_media::models::MediaResult,
    effective_app_id: &str,
    sgdb_grid: Option<String>,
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
    // True portrait covers first (library_600x900, SGDB grids), then
    // landscape capsules (capsule_616x353), then wide banners (header.jpg).
    let steam_ladder = crate::artwork_ladder::steam_portrait_ladder(effective_app_id);
    for (_, url) in &steam_ladder {
        if url.ends_with("/library_600x900.jpg") && !attempts.iter().any(|(_, e)| e == url) {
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
    for raw in [&media.poster_url, &media.local_hero_path] {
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

fn collect_candidates(
    media: &radial_media::models::MediaResult,
    own_app_id: &str,
) -> Vec<super::candidates::PickCandidate> {
    let roots: Vec<PathBuf> = super::candidates::local_roots();
    let mut candidates: Vec<super::candidates::PickCandidate> = Vec::new();
    for (source, value) in ordered_resolver_candidates(media) {
        if is_remote_candidate(&value) {
            continue;
        }
        if let Some(local) = super::candidates::validated_local_file(&value, &roots) {
            candidates.push(super::candidates::PickCandidate::local(source, local));
        }
    }
    for (source, url) in prioritized_remote_attempts(media, own_app_id, None) {
        if super::candidates::is_foreign_steam_url(&url, own_app_id) {
            continue;
        }
        candidates.push(super::candidates::PickCandidate::remote(source, &url));
    }
    candidates
}

/// Unified resolution behind `get_card_artwork`: explicit Game Groups
/// art -> resolver media (Fix Match ids honored) -> verified cache
/// (legacy/erroneous-manual landscape recheck once) -> portrait-first
/// remote picks -> guarded failure.
pub(super) fn resolve_card_artwork(
    dir: &Path,
    stem: &str,
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
) -> Result<String, String> {
    let lock = super::cache::stem_lock(stem);
    let _association_guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let (_credentials, start_revision) = super::capture_credentials_snapshot();
    let has_online_media = crate::media_online::load_online_config().worker_active();

    // Explicit Game Groups art always wins, regardless of shape.
    if let Some(local) = super::candidates::local_groups_art(name) {
        return Ok(super::card_artwork_path(dir, stem, &local));
    }

    let media = crate::media_commands::resolve_card_media_sync(unique_id, name, steam_app_id);
    let match_key = super::cache::match_key_for(unique_id, name, steam_app_id, &media);
    let override_key =
        super::cache::override_match_key_in(&crate::launcher_settings::data_dir(), unique_id);
    // An explicit Steam Fix Match selects its AppID; otherwise the
    // library's Steam AppID is authoritative so title-search fallback
    // can never borrow another game's/edition's Steam art.
    let own_app_id = if let Some(selected) = override_key
        .as_deref()
        .and_then(|key| key.strip_prefix("steam:"))
    {
        selected
    } else if !steam_app_id.trim().is_empty() {
        steam_app_id.trim()
    } else {
        media.app_id.trim()
    };
    // A cached sidecar that points at foreign-app Steam art must never
    // survive (even if it was associated with a manual non-Steam match).
    if super::cache::read_sidecar(dir, stem).is_some_and(|sidecar| {
        sidecar.match_key == match_key
            && super::candidates::is_foreign_steam_url(&sidecar.source_url, own_app_id)
    }) {
        super::cache::invalidate(dir, stem);
    }
    let candidates = collect_candidates(&media, own_app_id);
    let fail_blocked = super::fail_record_blocks_retry(dir, stem, start_revision, has_online_media);
    let mut fetch = |url: &str| safe_download_image_classified(url).map_err(|failure| failure.kind);
    use super::pick::Outcome;
    match super::pick::resolve_with_candidates(
        dir,
        stem,
        &match_key,
        // Fix Match selects a game ID, not an image: portrait-first applies.
        false,
        fail_blocked,
        &candidates,
        &mut fetch,
    ) {
        Outcome::Ready(path) => {
            remove_fail_record_locked(dir, stem);
            Ok(path)
        }
        Outcome::Blocked => Err("no verified artwork available (recently failed)".to_owned()),
        Outcome::Unavailable { transient } => {
            if !transient {
                super::write_fail_record_guarded(dir, stem, has_online_media, start_revision);
            }
            Err("no verified artwork available".to_owned())
        }
    }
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
