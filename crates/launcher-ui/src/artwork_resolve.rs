//! Unified card-artwork resolution: ONE backend pipeline for
//! every source (manual/local override → resolver media →
//! verified cache → Steam → SteamGridDB), always ending in the
//! normalized derivative. The frontend never sends URLs or paths
//! and never renders an original directly in a card.
//!
//! Security: local candidates must canonicalize under trusted
//! roots (app data dir, Documents/Game Groups/Art). Remote
//! candidates are downloaded only over HTTPS from allowlisted
//! provider CDN hosts, with manual redirect re-validation, no
//! credentials in URLs, size caps, and magic-byte validation.
//! Sidecars store query/fragment-stripped URLs — never
//! secret-bearing URLs.

use std::path::{Path, PathBuf};

#[path = "artwork_download.rs"]
mod download;

#[cfg(test)]
pub(crate) use download::validate_remote_image_url;
pub(crate) use download::{
    is_remote_candidate, safe_download_image, safe_download_image_classified, RemoteFailure,
};

/// URL safe for provenance storage: scheme/host/path only, no
/// query or fragment (which may carry tokens).
fn redacted_url(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(mut parsed) => {
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => raw.split(['?', '#']).next().unwrap_or(raw).to_owned(),
    }
}

fn allowed_local_roots() -> Vec<PathBuf> {
    let mut roots = vec![crate::launcher_settings::data_dir()];
    if let Some(docs) = dirs::document_dir() {
        roots.push(docs.join("Game Groups").join("Art"));
    }
    roots
        .into_iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect()
}

/// A resolver-supplied LOCAL path is usable only if it
/// canonicalizes under a trusted root (app data dir or the
/// Game Groups art folder). Anything else is refused.
pub(crate) fn validated_local_file(candidate: &str, roots: &[PathBuf]) -> Option<PathBuf> {
    let path = Path::new(candidate.trim());
    if !path.is_file() {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    roots
        .iter()
        .any(|root| canonical.starts_with(root))
        .then_some(canonical)
}

/// User local artwork (Documents/Game Groups/Art/<label>.jpg),
/// constructed server-side exactly like `get_local_game_art`.
fn local_groups_art(label: &str) -> Option<PathBuf> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    let safe: String = label
        .chars()
        .map(|ch| if "\\/:*?\"<>|".contains(ch) { ' ' } else { ch })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if safe.is_empty() {
        return None;
    }
    let path = dirs::document_dir()?
        .join("Game Groups")
        .join("Art")
        .join(format!("{safe}.jpg"));
    path.is_file().then_some(path)
}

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

/// Local-candidate pass: first usable LOCAL file (under trusted
/// roots) wins and is normalized. Returns the derivative path.
pub(crate) fn thumb_from_local_candidates(
    dir: &Path,
    stem: &str,
    candidates: &[String],
    roots: &[PathBuf],
) -> Option<String> {
    for candidate in candidates {
        if is_remote_candidate(candidate) {
            continue;
        }
        if let Some(local) = validated_local_file(candidate, roots) {
            return Some(super::card_artwork_path(dir, stem, &local));
        }
    }
    None
}

/// Persist already-downloaded bytes as a new original + association
/// sidecar, then normalize. Shared by the injected candidate path
/// and the server-built Steam/SGDB attempts.
fn persist_remote_bytes(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source_label: &str,
    url: &str,
    bytes: &[u8],
) -> Option<String> {
    let (original, _ext) = super::cache::store_original(dir, stem, bytes)?;
    let file_name = original.file_name()?.to_str()?;
    let (width, height) = crate::artwork_dims::image_dimensions(bytes).unwrap_or((0, 0));
    super::cache::write_sidecar_sized(
        dir,
        stem,
        match_key,
        source_label,
        &redacted_url(url),
        file_name,
        width,
        height,
    )?;
    Some(super::card_artwork_path(dir, stem, &original))
}

/// Remote-candidate pass: download (injected for tests; the
/// command passes `safe_download_image`), persist as a new
/// content-addressed original, write the authoritative association
/// sidecar, then normalize.
pub(crate) fn artwork_from_remote_candidate(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source_label: &str,
    url: &str,
    download: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<String> {
    let bytes = download(url)?;
    persist_remote_bytes(dir, stem, match_key, source_label, url, &bytes)
}

/// Cached association usable for this match: exact-sidecar lookup
/// plus real derivative validation. A cached original that cannot
/// produce a valid derivative is quarantined (sidecar removed,
/// originals kept) so resolution can try a fresh source.
pub(crate) fn cached_derivative(dir: &Path, stem: &str, match_key: &str) -> Option<String> {
    let cached = super::cache::find_cached(dir, stem, match_key)?;
    match super::thumb::ensure_card_thumbnail(dir, stem, &cached) {
        Some(derivative) => Some(derivative.to_string_lossy().into_owned()),
        None => {
            super::cache::invalidate(dir, stem);
            None
        }
    }
}

fn remove_fail_record_locked(dir: &Path, stem: &str) {
    let _lock = super::lock_artwork_config();
    let _ = std::fs::remove_file(dir.join(format!("{stem}.fail.json")));
}

/// Ordered remote candidates: portrait/box covers (`cover_url`, Steam `library_600x900`/`capsule_616x353`, SGDB) before wide banners (`poster_url`, `header.jpg`).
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

/// Unified resolution behind `get_card_artwork`: local Game Groups art →
/// resolver local files → verified cache → negative-cache gate → portrait
/// remote covers → wide banner fallbacks → guarded failure record.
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

    if let Some(local) = local_groups_art(name) {
        return Ok(super::card_artwork_path(dir, stem, &local));
    }

    let media = crate::media_commands::resolve_card_media_sync(unique_id, name, steam_app_id);
    let match_key = super::cache::match_key_for(unique_id, name, steam_app_id, &media);
    let candidates = ordered_resolver_candidates(&media);
    let roots = allowed_local_roots();
    let local_values: Vec<String> = candidates.iter().map(|(_, value)| value.clone()).collect();
    if let Some(found) = thumb_from_local_candidates(dir, stem, &local_values, &roots) {
        return Ok(found);
    }

    let effective_app_id = if media.app_id.trim().is_empty() {
        steam_app_id
    } else {
        media.app_id.trim()
    };
    let can_upgrade_portrait =
        super::steam_capsule_url(effective_app_id).is_some() || has_online_media;
    if can_upgrade_portrait && super::cache::is_legacy_landscape_sidecar(dir, stem, &match_key) {
        super::cache::invalidate(dir, stem);
    }
    if let Some(derivative) = cached_derivative(dir, stem, &match_key) {
        return Ok(derivative);
    }
    if super::fail_record_blocks_retry(dir, stem, start_revision, has_online_media) {
        return Err("no verified artwork available (recently failed)".to_owned());
    }

    for (source, url) in prioritized_remote_attempts(&media, effective_app_id, None) {
        if let Some(found) =
            artwork_from_remote_candidate(dir, stem, &match_key, source, &url, &safe_download_image)
        {
            remove_fail_record_locked(dir, stem);
            return Ok(found);
        }
    }

    super::write_fail_record_guarded(dir, stem, has_online_media, start_revision);
    Err("no verified artwork available".to_owned())
}

#[cfg(test)]
#[path = "artwork_resolve_tests.rs"]
mod tests;
