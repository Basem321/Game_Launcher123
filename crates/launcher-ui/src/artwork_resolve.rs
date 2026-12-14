//! Unified card-artwork resolution: ONE backend pipeline for
//! every source (manual/local override → resolver media →
//! verified cache → Steam → SteamGridDB), always ending in the
//! normalized derivative. The frontend never sends URLs or paths
//! and never renders an original directly in a card.
//!
//! Security: local candidates must canonicalize under trusted
//! roots (app data dir, Documents/Game Groups/Art). Remote
//! candidates are downloaded only over HTTPS from allowlisted
//! provider CDN hosts (plus the user-configured media-proxy
//! host), with manual redirect re-validation, no credentials in
//! URLs, size caps, and magic-byte validation. Sidecars store
//! query/fragment-stripped URLs — never secret-bearing URLs.

use std::path::{Path, PathBuf};

#[path = "artwork_download.rs"]
mod download;

#[cfg(test)]
pub(crate) use download::validate_remote_image_url;
pub(crate) use download::{is_remote_candidate, safe_download_image};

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

/// Store downloaded bytes as the preserved original for `stem`
/// (atomic tmp+rename, extension from magic bytes).
pub(crate) fn store_original(
    dir: &Path,
    stem: &str,
    bytes: &[u8],
) -> Option<(PathBuf, &'static str)> {
    let ext = super::image_extension(bytes)?;
    let final_path = dir.join(format!("{stem}.{ext}"));
    static WRITE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = WRITE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp_path = dir.join(format!("{stem}.tmp-{}-{seq}", std::process::id()));
    std::fs::write(&tmp_path, bytes).ok()?;
    std::fs::rename(&tmp_path, &final_path).ok()?;
    Some((final_path, ext))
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

/// Remote-candidate pass: download (injected for tests; the
/// command passes `safe_download_image`), persist as original
/// with a query-stripped provenance sidecar, then normalize.
pub(crate) fn artwork_from_remote_candidate(
    dir: &Path,
    stem: &str,
    source_label: &str,
    url: &str,
    download: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<String> {
    let bytes = download(url)?;
    let (original, _ext) = store_original(dir, stem, &bytes)?;
    super::write_sidecar(dir, stem, source_label, &redacted_url(url));
    Some(super::card_artwork_path(dir, stem, &original))
}

fn remove_fail_record_locked(dir: &Path, stem: &str) {
    let _lock = super::lock_artwork_config();
    let _ = std::fs::remove_file(dir.join(format!("{stem}.fail.json")));
}

/// Unified resolution behind `get_card_artwork`. Precedence:
/// local Game Groups art → resolver local files → verified
/// artwork cache → negative-cache gate → resolver remote →
/// Steam capsule/header → SteamGridDB → guarded failure record.
/// Every success returns the normalized derivative (or the
/// original when derivative generation is unavailable).
pub(super) fn resolve_card_artwork(
    dir: &Path,
    stem: &str,
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
) -> Result<String, String> {
    let (credentials, start_revision) = super::capture_credentials_snapshot();
    let has_sgdb_key = !credentials.steam_grid_db_api_key.trim().is_empty();

    // 1. User local artwork (Documents/Game Groups/Art).
    if let Some(local) = local_groups_art(name) {
        return Ok(super::card_artwork_path(dir, stem, &local));
    }

    // 2. Resolver media (manual Fix Match overrides are applied
    //    inside the resolver), local candidates first.
    let media = crate::media_commands::resolve_card_media_sync(unique_id, name, steam_app_id);
    let candidates = ordered_resolver_candidates(&media);
    let roots = allowed_local_roots();
    let local_values: Vec<String> = candidates.iter().map(|(_, value)| value.clone()).collect();
    if let Some(found) = thumb_from_local_candidates(dir, stem, &local_values, &roots) {
        return Ok(found);
    }
    let first_remote = candidates
        .iter()
        .find(|(_, value)| is_remote_candidate(value))
        .map(|(label, value)| (*label, value.clone()));

    // 3. Existing verified artwork cache.
    if let Some(cached) = super::find_cached(dir, stem) {
        return Ok(super::card_artwork_path(dir, stem, &cached));
    }

    // 4. Negative-cache gate before any further network work.
    if super::fail_record_blocks_retry(dir, stem, start_revision, has_sgdb_key) {
        return Err("no verified artwork available (recently failed)".to_owned());
    }

    // 5a. Remote resolver candidate (validated download), then
    // Steam capsule/header and SGDB attempts (server-built URLs).
    if let Some((label, url)) = &first_remote {
        if let Some(found) =
            artwork_from_remote_candidate(dir, stem, label, url, &|u| safe_download_image(u))
        {
            remove_fail_record_locked(dir, stem);
            return Ok(found);
        }
    }
    let mut attempts: Vec<(&'static str, String)> = Vec::new();
    if let Some(url) = super::steam_capsule_url(steam_app_id) {
        attempts.push(("Steam", url));
    }
    if let Some(url) = super::steam_header_url(steam_app_id) {
        attempts.push(("Steam", url));
    }
    if has_sgdb_key && !name.trim().is_empty() {
        if let Some(url) = super::sgdb::sgdb_grid_url(name, &credentials.steam_grid_db_api_key) {
            attempts.push(("SteamGridDB", url));
        }
    }
    for (source, url) in attempts {
        let Some(bytes) = super::download(&url) else {
            continue;
        };
        let Some((original, _ext)) = store_original(dir, stem, &bytes) else {
            continue;
        };
        super::write_sidecar(dir, stem, source, &url);
        remove_fail_record_locked(dir, stem);
        return Ok(super::card_artwork_path(dir, stem, &original));
    }

    super::write_fail_record_guarded(dir, stem, has_sgdb_key, start_revision);
    Err("no verified artwork available".to_owned())
}

#[cfg(test)]
#[path = "artwork_resolve_tests.rs"]
mod tests;
