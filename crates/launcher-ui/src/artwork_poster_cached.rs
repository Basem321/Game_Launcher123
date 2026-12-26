//! Cached-art lookup helpers for the poster pipeline: provenance-verified
//! portraits and built posters, plus transitional `Recovered` art that is
//! shown only until a verified image replaces it. Never deletes files.

use crate::artwork_commands::{cache, thumb};
use crate::artwork_poster::PosterRequest;
use crate::artwork_poster_builders::{result_from_sidecar, PosterResult};
use crate::artwork_provenance::sidecar_provenance_ok;

fn allowed_steam_ids(req: &PosterRequest<'_>) -> Vec<String> {
    let mut ids = vec![
        req.own_steam_app_id.to_owned(),
        req.own_media.app_id.clone(),
    ];
    if let Some(b) = &req.base {
        ids.push(b.art_app_id.to_owned());
        ids.push(b.media.app_id.clone());
    }
    ids
}

pub(crate) fn sidecar_valid_for(req: &PosterRequest<'_>, s: &cache::ArtworkSidecar) -> bool {
    sidecar_provenance_ok(s, &allowed_steam_ids(req))
}

pub(crate) fn cached_portrait_result(
    req: &PosterRequest<'_>,
    expected_key: &str,
) -> Option<PosterResult> {
    let s = cache::read_sidecar(req.dir, req.stem)?;
    if s.provider == "Recovered" || !sidecar_valid_for(req, &s) || s.match_key != expected_key {
        return None;
    }
    if !s.manual && (s.is_landscape || s.tier >= 4) {
        return None;
    }
    let cached = cache::find_cached(req.dir, req.stem, expected_key)?;
    let thumb_path = thumb::ensure_card_thumbnail(req.dir, req.stem, &cached)?;
    result_from_sidecar(req.dir, req.stem, thumb_path)
}

pub(crate) fn cached_built_result(
    req: &PosterRequest<'_>,
    expected_key: &str,
    strict_key: bool,
) -> Option<PosterResult> {
    let s = cache::read_sidecar(req.dir, req.stem)?;
    if s.provider == "Recovered" || !sidecar_valid_for(req, &s) || s.manual {
        return None;
    }
    if strict_key && s.match_key != expected_key {
        return None;
    }
    if !(s.tier >= 4 || (s.tier == 0 && s.is_landscape)) {
        return None;
    }
    let original = req.dir.join(&s.original_file);
    if !original.is_file() {
        return None;
    }
    let thumb_path = thumb::ensure_card_thumbnail(req.dir, req.stem, &original)?;
    result_from_sidecar(req.dir, req.stem, thumb_path)
}

/// Transitional unverified art (`provider: "Recovered"`) shown only until a
/// verified replacement exists. Never treated as a verified cached portrait.
pub(crate) fn cached_recovered_result(req: &PosterRequest<'_>) -> Option<PosterResult> {
    let s = cache::read_sidecar(req.dir, req.stem)?;
    if s.provider != "Recovered" {
        return None;
    }
    let original = req.dir.join(&s.original_file);
    if !original.is_file() {
        return None;
    }
    let thumb_path = thumb::ensure_card_thumbnail(req.dir, req.stem, &original)?;
    let mut res = result_from_sidecar(req.dir, req.stem, thumb_path)?;
    res.provider = "Recovered".to_owned();
    res.is_landscape = false;
    res.tier = if s.is_landscape { 5 } else { 4 };
    res.show_title = s.is_landscape;
    Some(res)
}

pub(crate) fn keep_old(
    cached_portrait: Option<PosterResult>,
    built: Option<PosterResult>,
    recovered: Option<PosterResult>,
) -> Option<PosterResult> {
    if let Some(mut res) = cached_portrait {
        res.tier = if res.tier == 3 { 3 } else { 2 };
        res.show_title = false;
        return Some(res);
    }
    built.or(recovered)
}
