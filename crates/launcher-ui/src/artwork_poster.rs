//! The ONE 6-tier card poster pipeline (strict order):
//!   1. User's explicit choice (Game Groups art or manual sidecar).
//!   2. Real portrait cover from any linked source of the game's own identity.
//!   3. Companion, Demo, Playtest or Beta: base game's portrait art after a
//!      strict full-title match (`inheritedFrom` recorded).
//!   4. Built poster from hero + logo (hero cropped to 2:3, logo contained).
//!   5. Designed poster from a banner (sharp top + lifted color gradient; HTML/CSS title).
//!   6. Designed poster from nothing (exe icon + title on theme-colored gradient).
//!
//! Cached portraits/posters are served offline; `upgrade` rechecks replace a built
//! poster with a real portrait automatically. A failed fetch never destroys an existing sidecar.

use crate::artwork_commands::{cache, thumb};
use crate::artwork_poster_builders::{
    build_tier6_poster, persist_bytes_and_sidecar, result_from_sidecar, try_tier4_hero_logo,
    try_tier5_banner, FetchFn, PosterResult,
};
use crate::artwork_poster_sources::ArtSource;
use crate::artwork_poster_tiers::{try_tier2_portrait, try_tier3_base};
use crate::artwork_provenance::sidecar_provenance_ok;
use radial_media::models::MediaResult;
use radial_media::steam_queue::SteamBrowseAssets;
use std::path::PathBuf;

pub struct BaseArtInput<'a> {
    pub name: &'a str,
    pub match_key: &'a str,
    pub art_app_id: &'a str,
    pub media: &'a MediaResult,
    pub browse: Option<&'a SteamBrowseAssets>,
    /// Base's own cached, provenance-verified portrait `(path, provider, sourceUrl)`.
    pub cached_portrait: Option<(PathBuf, String, String)>,
}

pub struct PosterRequest<'a> {
    pub dir: &'a std::path::Path,
    pub stem: &'a str,
    pub own_match_key: &'a str,
    pub own_steam_app_id: &'a str,
    pub own_media: &'a MediaResult,
    pub browse_own: Option<&'a SteamBrowseAssets>,
    pub base: Option<BaseArtInput<'a>>,
    pub manual_art: Option<&'a PathBuf>,
    pub own_banner: Option<PathBuf>,
    pub icon_png: Option<Vec<u8>>,
    pub theme_color: [u8; 3],
    pub upgrade: bool,
}

fn expected_match_key<'a>(req: &'a PosterRequest<'_>) -> &'a str {
    req.base
        .as_ref()
        .map(|b| b.match_key)
        .unwrap_or(req.own_match_key)
}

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

fn sidecar_valid_for(req: &PosterRequest<'_>, s: &cache::ArtworkSidecar) -> bool {
    let ids = allowed_steam_ids(req);
    sidecar_provenance_ok(s, &ids)
}

/// Cached manual choice (tier 1) or real portrait (tiers 2/3). Non-manual
/// landscape art and built posters (tier >= 4) are never served from here.
fn cached_portrait_result(req: &PosterRequest<'_>, expected_key: &str) -> Option<PosterResult> {
    let s = cache::read_sidecar(req.dir, req.stem)?;
    if !sidecar_valid_for(req, &s) || s.match_key != expected_key {
        return None;
    }
    if !s.manual && (s.is_landscape || s.tier >= 4) {
        return None;
    }
    let cached = cache::find_cached(req.dir, req.stem, expected_key)?;
    let thumb_path = thumb::ensure_card_thumbnail(req.dir, req.stem, &cached)?;
    result_from_sidecar(req.dir, req.stem, thumb_path)
}

fn cached_built_result(req: &PosterRequest<'_>, expected_key: &str) -> Option<PosterResult> {
    let s = cache::read_sidecar(req.dir, req.stem)?;
    if !sidecar_valid_for(req, &s) || s.match_key != expected_key || s.manual {
        return None;
    }
    let is_built = s.tier >= 4 || (s.tier == 0 && s.is_landscape);
    if !is_built {
        return None;
    }
    let original = req.dir.join(&s.original_file);
    if !original.is_file() {
        return None;
    }
    let thumb_path = thumb::ensure_card_thumbnail(req.dir, req.stem, &original)?;
    let mut res = result_from_sidecar(req.dir, req.stem, thumb_path)?;
    if res.tier < 4 {
        res.tier = 5;
        res.show_title = true;
    }
    Some(res)
}

pub(crate) fn resolve_poster(
    req: &PosterRequest<'_>,
    fetch: &mut FetchFn<'_>,
) -> Result<PosterResult, String> {
    let lock = cache::stem_lock(req.stem);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let expected_key = expected_match_key(req);
    let dir = req.dir;

    // Invalidate unprovenanced / foreign-AppID associations up front (originals kept).
    if cache::read_sidecar(dir, req.stem).is_some_and(|s| !sidecar_valid_for(req, &s)) {
        cache::invalidate(dir, req.stem);
    }

    // Tier 1a: explicit Game Groups art (user file choice, read fresh).
    if let Some(manual_path) = req.manual_art {
        if let Ok(bytes) = std::fs::read(manual_path) {
            let valid = thumb::decode_bounded(&bytes).is_some();
            if valid
                && persist_bytes_and_sidecar(
                    dir,
                    req.stem,
                    &bytes,
                    expected_key,
                    "Game Groups Art",
                    "",
                    1,
                    true,
                    "own-banner",
                    "",
                    "",
                    "",
                )
                .is_some()
            {
                return finish_result(dir, req.stem);
            }
        }
    }

    // Tier 1b: manual sidecar (explicit user choice unchanged, never auto-replaced).
    if let Some(s) = cache::read_sidecar(dir, req.stem) {
        if s.manual && s.match_key == expected_key {
            if let Some(res) = cached_portrait_result(req, expected_key) {
                let show_title = res.show_title;
                return Ok(PosterResult {
                    tier: 1,
                    show_title,
                    ..res
                });
            }
        }
    }

    // Existing cached real portrait: serve immediately offline (no network).
    let cached_portrait = cached_portrait_result(req, expected_key);
    if !req.upgrade {
        if let Some(mut res) = cached_portrait.clone() {
            res.tier = if res.tier == 3 { 3 } else { 2 };
            res.show_title = false;
            return Ok(res);
        }
    }

    // Cached built poster: serve offline now; on upgrade only a new portrait replaces it.
    let built_cache = cached_built_result(req, expected_key);
    if !req.upgrade {
        if let Some(res) = &built_cache {
            return Ok(res.clone());
        }
    }

    // Tier 2: real portrait cover from the game's own identity.
    if try_tier2_portrait(req, expected_key, fetch).is_some() {
        if let Ok(res) = finish_result(dir, req.stem) {
            return Ok(res);
        }
    }

    // Tier 3: companion / Demo / Playtest / Beta inherits base portrait art.
    if let Some(base) = &req.base {
        if try_tier3_base(req, base, fetch).is_some() {
            return finish_result(dir, req.stem);
        }
    }

    // Recheck found nothing new: keep the existing real portrait or built poster.
    if let Some(mut res) = cached_portrait {
        res.tier = if res.tier == 3 { 3 } else { 2 };
        res.show_title = false;
        return Ok(res);
    }
    if let Some(built) = built_cache {
        return Ok(built);
    }

    // Active art source for tiers 4 & 5: inherited base art when linked, else own.
    let inherited_name = req.base.as_ref().map(|b| b.name).unwrap_or("");
    let (active_media, active_app_id, active_browse) = match &req.base {
        Some(b) => (b.media, b.art_app_id, b.browse),
        None => {
            let app_id = if !req.own_steam_app_id.trim().is_empty() {
                req.own_steam_app_id.trim()
            } else {
                req.own_media.app_id.as_str()
            };
            (req.own_media, app_id, req.browse_own)
        }
    };

    // Tier 4: built poster from hero + logo.
    let t4 = try_tier4_hero_logo(
        dir,
        req.stem,
        expected_key,
        active_media,
        active_app_id,
        active_browse,
        inherited_name,
        fetch,
    );
    if t4.is_some() {
        return finish_result(dir, req.stem);
    }

    // Tier 5: designed poster from a usable banner.
    let cached_banner = cache::read_sidecar(dir, req.stem)
        .filter(|s| s.match_key == expected_key && sidecar_valid_for(req, s) && s.is_landscape)
        .map(|s| ArtSource {
            provider: if s.provider.is_empty() {
                "Resolver".to_owned()
            } else {
                s.provider
            },
            url: s.source_url.clone(),
            local: Some(dir.join(&s.original_file)),
            origin: if s.origin == "own-banner" {
                "own-banner".to_owned()
            } else {
                "remote".to_owned()
            },
        })
        .filter(|a| a.local.as_ref().is_some_and(|p| p.is_file()));
    if try_tier5_banner(
        dir,
        req.stem,
        expected_key,
        active_media,
        active_app_id,
        active_browse,
        cached_banner,
        req.own_banner.clone(),
        inherited_name,
        fetch,
    )
    .is_some()
    {
        return finish_result(dir, req.stem);
    }

    // Tier 6: designed poster from exe icon + title on theme-colored background.
    if build_tier6_poster(
        dir,
        req.stem,
        expected_key,
        req.icon_png.as_deref(),
        req.theme_color,
        inherited_name,
    )
    .is_some()
    {
        return finish_result(dir, req.stem);
    }
    Err("poster pipeline could not write a derivative".to_owned())
}

fn finish_result(dir: &std::path::Path, stem: &str) -> Result<PosterResult, String> {
    let s = cache::read_sidecar(dir, stem).ok_or("sidecar missing after persist")?;
    let orig = dir.join(&s.original_file);
    let thumb_path =
        thumb::ensure_card_thumbnail(dir, stem, &orig).ok_or("thumbnail missing after persist")?;
    result_from_sidecar(dir, stem, thumb_path).ok_or_else(|| "result build failed".to_owned())
}
