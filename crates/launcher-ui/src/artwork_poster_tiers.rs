//! Tier 2 (own real portrait) and tier 3 (inherited base portrait) fetchers
//! for the 6-tier poster pipeline. Pure: all network access goes through the
//! injected `FetchFn`, so every test runs offline.

use crate::artwork_commands::{cache, thumb};
use crate::artwork_poster::PosterRequest;
use crate::artwork_poster_builders::{persist_bytes_and_sidecar, read_art_bytes, FetchFn};
use crate::artwork_poster_sources::{is_real_portrait, portrait_sources};
use crate::artwork_provenance::sidecar_provenance_ok;
use crate::companion_store::BaseRef;

pub(crate) fn base_cached_portrait(
    dir: &std::path::Path,
    base: &BaseRef,
    base_media: &radial_media::models::MediaResult,
) -> Option<(std::path::PathBuf, String, String)> {
    let identity = if base.unique_id.trim().is_empty() {
        base.name.as_str()
    } else {
        base.unique_id.as_str()
    };
    let bstem = crate::artwork_commands::cache_stem(identity);
    let s = cache::read_sidecar(dir, &bstem)?;
    if s.is_landscape || s.tier >= 4 {
        return None;
    }
    let ids = [base.steam_app_id.clone(), base_media.app_id.clone()];
    if !sidecar_provenance_ok(&s, &ids) {
        return None;
    }
    let orig = dir.join(&s.original_file);
    orig.is_file().then_some((orig, s.provider, s.source_url))
}

pub(crate) fn try_tier2_portrait(
    req: &PosterRequest<'_>,
    match_key: &str,
    fetch: &mut FetchFn<'_>,
) -> Option<String> {
    let art_app_id = if !req.own_steam_app_id.trim().is_empty() {
        req.own_steam_app_id.trim()
    } else {
        req.own_media.app_id.trim()
    };
    for src in portrait_sources(req.own_media, art_app_id, req.browse_own)
        .into_iter()
        .take(6)
    {
        let Ok(bytes) = read_art_bytes(&src, fetch) else {
            continue;
        };
        let Some(img) = thumb::decode_bounded(&bytes) else {
            continue;
        };
        if !is_real_portrait(&img) {
            continue;
        }
        if let Some(p) = persist_bytes_and_sidecar(
            req.dir,
            req.stem,
            &bytes,
            match_key,
            &src.provider,
            &src.url,
            2,
            false,
            "remote",
            "",
            "",
            "",
        ) {
            return Some(p);
        }
    }
    None
}

pub(crate) fn try_tier3_base(
    req: &PosterRequest<'_>,
    base: &crate::artwork_poster::BaseArtInput<'_>,
    fetch: &mut FetchFn<'_>,
) -> Option<String> {
    // Offline-first: reuse base's own provenance-verified portrait original.
    if let Some((path, provider, url)) = &base.cached_portrait {
        if let Ok(bytes) = std::fs::read(path) {
            if let Some(img) = thumb::decode_bounded(&bytes) {
                if is_real_portrait(&img) {
                    if let Some(p) = persist_bytes_and_sidecar(
                        req.dir,
                        req.stem,
                        &bytes,
                        base.match_key,
                        provider,
                        url,
                        3,
                        false,
                        "remote",
                        "",
                        "",
                        base.name,
                    ) {
                        return Some(p);
                    }
                }
            }
        }
    }
    for src in portrait_sources(base.media, base.art_app_id, base.browse)
        .into_iter()
        .take(6)
    {
        let Ok(bytes) = read_art_bytes(&src, fetch) else {
            continue;
        };
        let Some(img) = thumb::decode_bounded(&bytes) else {
            continue;
        };
        if !is_real_portrait(&img) {
            continue;
        }
        if let Some(p) = persist_bytes_and_sidecar(
            req.dir,
            req.stem,
            &bytes,
            base.match_key,
            &src.provider,
            &src.url,
            3,
            false,
            "remote",
            "",
            "",
            base.name,
        ) {
            return Some(p);
        }
    }
    None
}
