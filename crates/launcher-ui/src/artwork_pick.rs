//! Portrait-first card-artwork selection and cache transitions.
//!
//! Portrait/near-square images (`w/h <= 1.15`, the same threshold as
//! `artwork_thumb_fit::LANDSCAPE_RATIO_THRESHOLD`) win across local
//! resolver files and every remote candidate. The first landscape is
//! only remembered and used when no portrait exists. Explicit image
//! choices (Game Groups art) win regardless of shape; a Fix Match that
//! only selects a game ID is not an image choice.

#![cfg(test)]
use super::cache;
use super::candidates::{is_portrait_dimensions, read_dimensions, redacted_url, PickCandidate};
use super::thumb;
use crate::artwork_queue::RetryKind;
use std::path::Path;

pub(crate) enum Outcome {
    Ready(String),
    Blocked,
    Unavailable { transient: bool },
}

#[cfg(test)]
pub(crate) fn cached_derivative(dir: &Path, stem: &str, match_key: &str) -> Option<String> {
    let cached = cache::find_cached(dir, stem, match_key)?;
    // Never delete the sidecar on a failed decode/thumbnail: a failed
    // re-resolve must not remove existing artwork before a valid replacement.
    thumb::ensure_card_thumbnail(dir, stem, &cached)
        .map(|derivative| derivative.to_string_lossy().into_owned())
}

/// Persist picked bytes as a new content-addressed original + sidecar,
/// then normalize into the card derivative.
#[allow(clippy::too_many_arguments)]
#[cfg(test)]
pub(crate) fn persist_picked(
    dir: &Path,
    stem: &str,
    match_key: &str,
    source_label: &str,
    url: &str,
    bytes: &[u8],
    manual: bool,
    version: u64,
) -> Option<String> {
    let (original, _ext) = cache::store_original(dir, stem, bytes)?;
    let file_name = original.file_name()?.to_str()?;
    let (width, height) = read_dimensions(bytes);
    let redacted = if url.is_empty() {
        String::new()
    } else {
        redacted_url(url)
    };
    cache::write_sidecar_entry(
        dir,
        stem,
        match_key,
        source_label,
        &redacted,
        file_name,
        width,
        height,
        manual,
        version,
    )?;
    Some(super::card_artwork_path(dir, stem, &original))
}

#[cfg(test)]
pub(crate) fn is_transient(kind: RetryKind) -> bool {
    matches!(
        kind,
        RetryKind::Network | RetryKind::RateLimited | RetryKind::ServerError
    )
}

fn fetch_candidate(
    candidate: &PickCandidate,
    fetch_remote: &mut dyn FnMut(&str) -> Result<Vec<u8>, RetryKind>,
) -> Result<Vec<u8>, Option<RetryKind>> {
    if let Some(path) = &candidate.local {
        return std::fs::read(path).map_err(|_| None);
    }
    fetch_remote(&candidate.url).map_err(Some)
}

/// Try candidates in order: explicit art (manual) or the first portrait
/// wins immediately; the first landscape is remembered and only used if
/// no portrait exists. `portrait_only` keeps an already-cached legacy
/// landscape untouched while a portrait is sought.
#[cfg(test)]
pub(crate) fn pick_and_persist(
    dir: &Path,
    stem: &str,
    match_key: &str,
    manual: bool,
    portrait_only: bool,
    candidates: &[PickCandidate],
    fetch_remote: &mut dyn FnMut(&str) -> Result<Vec<u8>, RetryKind>,
) -> (Option<String>, bool) {
    let mut transient = false;
    let mut landscape: Option<(&PickCandidate, Vec<u8>)> = None;
    for candidate in candidates {
        let bytes = match fetch_candidate(candidate, fetch_remote) {
            Ok(bytes) => bytes,
            Err(Some(kind)) if is_transient(kind) => {
                transient = true;
                continue;
            }
            Err(_) => continue,
        };
        let (width, height) = read_dimensions(&bytes);
        let portrait = is_portrait_dimensions(width, height);
        if manual || portrait {
            if let Some(derivative) = persist_picked(
                dir,
                stem,
                match_key,
                &candidate.source,
                &candidate.url,
                &bytes,
                manual,
                cache::SIDECAR_VERSION,
            ) {
                return (Some(derivative), transient);
            }
        }
        if landscape.is_none() {
            landscape = Some((candidate, bytes));
        }
    }
    if portrait_only {
        return (None, transient);
    }
    if let Some((candidate, bytes)) = landscape {
        // A transient failure means portrait sources were not ruled out:
        // stay on the legacy schema so the next call rechecks.
        let version = if transient { 2 } else { cache::SIDECAR_VERSION };
        if let Some(derivative) = persist_picked(
            dir,
            stem,
            match_key,
            &candidate.source,
            &candidate.url,
            &bytes,
            manual,
            version,
        ) {
            return (Some(derivative), transient);
        }
    }
    (None, transient)
}

/// Full cache/candidate decision for one game. An existing portrait
/// association is served untouched. `manual` means an explicit image
/// choice (never a game-ID-only Fix Match); otherwise an old Fix Match
/// manual flag is repaired, and ANY non-manual landscape sidecar (any
/// `SIDECAR_VERSION`) is rechecked for a portrait without ever marking it
/// final: a downloaded portrait replaces it, otherwise the old banner stays.
/// Transient failures never write sidecars or burn a "checked once" budget.
#[cfg(test)]
pub(crate) fn resolve_with_candidates(
    dir: &Path,
    stem: &str,
    match_key: &str,
    manual: bool,
    fail_blocked: bool,
    candidates: &[PickCandidate],
    fetch_remote: &mut dyn FnMut(&str) -> Result<Vec<u8>, RetryKind>,
) -> Outcome {
    if !manual {
        super::identity::repair_manual_sidecar(dir, stem, match_key);
    }
    let cached = cached_derivative(dir, stem, match_key);
    let legacy = !manual && cache::is_legacy_landscape_sidecar(dir, stem, match_key);
    if let Some(path) = cached {
        if !legacy {
            let needs_manual_mark = manual
                && cache::read_sidecar(dir, stem).is_some_and(|sidecar| {
                    !sidecar.manual || sidecar.version < cache::SIDECAR_VERSION
                });
            if needs_manual_mark {
                cache::mark_sidecar_final(dir, stem, match_key, true);
            }
            return Outcome::Ready(path);
        }
        let (upgraded, _transient) =
            pick_and_persist(dir, stem, match_key, false, true, candidates, fetch_remote);
        if let Some(derivative) = upgraded {
            return Outcome::Ready(derivative);
        }
        return Outcome::Ready(path);
    }
    if fail_blocked {
        return Outcome::Blocked;
    }
    let (picked, transient) = pick_and_persist(
        dir,
        stem,
        match_key,
        manual,
        false,
        candidates,
        fetch_remote,
    );
    match picked {
        Some(derivative) => Outcome::Ready(derivative),
        None => Outcome::Unavailable { transient },
    }
}
