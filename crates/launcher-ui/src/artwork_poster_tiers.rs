//! Tier 2 (own real portrait) and tier 3 (inherited base portrait) fetchers
//! for the 6-tier poster pipeline. Pure: all network access goes through the
//! injected `FetchFn`, so every test runs offline.

use crate::artwork_commands::{cache, thumb};
use crate::artwork_poster::PosterRequest;
use crate::artwork_poster_builders::{
    persist_bytes_and_sidecar, read_art_bytes, try_tier4_hero_logo, try_tier5_banner, FetchFn,
};
use crate::artwork_poster_sources::{is_real_portrait, portrait_sources, ArtSource};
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

#[allow(clippy::too_many_arguments)]
fn try_portrait_list(
    req: &PosterRequest<'_>,
    tier: u8,
    match_key: &str,
    inherited_from: &str,
    media: &radial_media::models::MediaResult,
    art_app_id: &str,
    browse: Option<&radial_media::steam_queue::SteamBrowseAssets>,
    fetch: &mut FetchFn<'_>,
) -> Option<String> {
    let log = |provider: &str, url: &str, msg: &str| {
        crate::artwork_log::log_candidate(req.dir, req.stem, tier, provider, url, msg);
    };
    for src in portrait_sources(media, art_app_id, browse)
        .into_iter()
        .take(12)
    {
        let bytes = match read_art_bytes(&src, fetch) {
            Ok(b) => b,
            Err(kind) => {
                log(
                    &src.provider,
                    &src.url,
                    &format!("reject: fetch {}", kind.label()),
                );
                continue;
            }
        };
        let Some(img) = thumb::decode_bounded(&bytes) else {
            log(
                &src.provider,
                &src.url,
                &format!("reject: decode failed (bytes={})", bytes.len()),
            );
            continue;
        };
        if !is_real_portrait(&img) {
            log(
                &src.provider,
                &src.url,
                &format!(
                    "reject: not portrait ({}x{}, bytes={})",
                    img.width(),
                    img.height(),
                    bytes.len()
                ),
            );
            continue;
        }
        if let Some(p) = persist_bytes_and_sidecar(
            req.dir,
            req.stem,
            &bytes,
            match_key,
            &src.provider,
            &src.url,
            tier,
            false,
            "remote",
            "",
            "",
            inherited_from,
        ) {
            log(
                &src.provider,
                &src.url,
                &format!(
                    "accept: {}x{} ({} bytes)",
                    img.width(),
                    img.height(),
                    bytes.len()
                ),
            );
            return Some(p);
        }
        log(
            &src.provider,
            &src.url,
            &format!("reject: persist failed ({} bytes)", bytes.len()),
        );
    }
    None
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
    try_portrait_list(
        req,
        2,
        match_key,
        "",
        req.own_media,
        art_app_id,
        req.browse_own,
        fetch,
    )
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
                        crate::artwork_log::log_candidate(
                            req.dir,
                            req.stem,
                            3,
                            provider,
                            url,
                            &format!("accept: cached base {}x{}", img.width(), img.height()),
                        );
                        return Some(p);
                    }
                }
            }
        }
    }
    try_portrait_list(
        req,
        3,
        base.match_key,
        base.name,
        base.media,
        base.art_app_id,
        base.browse,
        fetch,
    )
}

/// Tiers 4 (hero + logo) and 5 (banner layout) using active inherited/own media.
/// Built art only replaces an existing poster when called by `resolve_poster`.
pub(crate) fn try_built_tier(
    req: &PosterRequest<'_>,
    match_key: &str,
    tier: u8,
    fetch: &mut FetchFn<'_>,
) -> bool {
    let (media, app_id, browse) = match &req.base {
        Some(b) => (b.media, b.art_app_id, b.browse),
        None => {
            let a = if !req.own_steam_app_id.trim().is_empty() {
                req.own_steam_app_id.trim()
            } else {
                req.own_media.app_id.as_str()
            };
            (req.own_media, a, req.browse_own)
        }
    };
    let inherited = req.base.as_ref().map(|b| b.name).unwrap_or("");
    if tier == 4 {
        return try_tier4_hero_logo(
            req.dir, req.stem, match_key, media, app_id, browse, inherited, fetch,
        )
        .is_some();
    }
    // Only provenance-verified, non-Recovered landscape art may be reused offline
    // as a tier 5 banner source (Recovered must never be laundered into verified).
    let cached_banner = cache::read_sidecar(req.dir, req.stem)
        .filter(|s| {
            s.provider != "Recovered"
                && s.is_landscape
                && crate::artwork_poster::sidecar_valid_for(req, s)
        })
        .map(|s| ArtSource {
            provider: if s.provider.is_empty() {
                "Resolver".to_owned()
            } else {
                s.provider
            },
            url: s.source_url.clone(),
            local: Some(req.dir.join(&s.original_file)),
            origin: if s.origin == "own-banner" {
                "own-banner".to_owned()
            } else {
                "remote".to_owned()
            },
        })
        .filter(|a| a.local.as_ref().is_some_and(|p| p.is_file()));
    try_tier5_banner(
        req.dir,
        req.stem,
        match_key,
        media,
        app_id,
        browse,
        cached_banner,
        req.own_banner.clone(),
        inherited,
        fetch,
    )
    .is_some()
}
