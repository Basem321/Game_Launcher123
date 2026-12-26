//! The ONE 6-tier card poster pipeline (strict order):
//!   1. User's explicit choice (Game Groups art or manual sidecar).
//!   2. Real portrait cover from any linked source of the game's own identity.
//!   3. Companion, Demo, Playtest or Beta: base game's portrait art after a
//!      strict full-title match (`inheritedFrom` recorded).
//!   4. Built poster from hero + logo (hero cropped to 2:3, logo contained).
//!   5. Designed poster from a banner (sharp top + lifted color gradient; HTML/CSS title).
//!   6. Designed poster from nothing (exe icon + title on theme-colored gradient).
//!
//! Cached portraits/posters are served offline; rechecks (`upgrade` / rescan /
//! retryable fetch-failure backoff / previously saved posters) try every tier
//! better than the current one and only replace on success. A failed fetch or
//! offline recheck never deletes or overwrites an existing working sidecar.

use crate::artwork_commands::{cache, thumb};
use crate::artwork_poster_builders::{
    build_tier6_poster, result_from_sidecar, FetchFn, PosterResult,
};
pub(crate) use crate::artwork_poster_cached::sidecar_valid_for;
use crate::artwork_poster_cached::{
    cached_built_result, cached_portrait_result, cached_recovered_result, keep_old,
};
use crate::artwork_poster_recheck as recheck;
use crate::artwork_poster_tiers::{try_built_tier, try_tier2_portrait, try_tier3_base};
use radial_media::models::MediaResult;
use radial_media::steam_queue::SteamBrowseAssets;
use std::cell::Cell;
use std::path::PathBuf;

pub struct BaseArtInput<'a> {
    pub name: &'a str,
    pub match_key: &'a str,
    pub art_app_id: &'a str,
    pub media: &'a MediaResult,
    pub browse: Option<&'a SteamBrowseAssets>,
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
    pub recheck: bool,
}

fn expected_match_key<'a>(req: &'a PosterRequest<'_>) -> &'a str {
    req.base
        .as_ref()
        .map(|b| b.match_key)
        .unwrap_or(req.own_match_key)
}

pub(crate) fn resolve_poster(
    req: &PosterRequest<'_>,
    fetch: &mut FetchFn<'_>,
) -> Result<PosterResult, String> {
    let lock = cache::stem_lock(req.stem);
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let expected_key = expected_match_key(req);
    let dir = req.dir;

    // Tier 1a: explicit Game Groups art (user file choice, read fresh).
    if let Some(manual_path) = req.manual_art {
        if let Ok(bytes) = std::fs::read(manual_path) {
            if thumb::decode_bounded(&bytes).is_some()
                && crate::artwork_poster_builders::persist_bytes_and_sidecar(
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
    // Tier 1b: manual sidecar (explicit user choice, never auto-replaced).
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

    // Never invalidate/delete working sidecars up front: replacements are
    // persisted atomically only after new verified bytes exist.
    let sidecar_now = cache::read_sidecar(dir, req.stem);
    let cached_portrait = cached_portrait_result(req, expected_key);
    let built_strict = cached_built_result(req, expected_key, true);
    let built_any = built_strict
        .clone()
        .or_else(|| cached_built_result(req, expected_key, false));
    let recovered_cache = cached_recovered_result(req);
    let has_working = cached_portrait.is_some() || built_any.is_some() || recovered_cache.is_some();

    let state = recheck::read_state(dir, req.stem);
    let now = recheck::now_ms();
    let due_auto = sidecar_now
        .as_ref()
        .is_some_and(|s| recheck::auto_recheck_due_for(s, &state, now));
    let full_recheck = req.recheck || state.force_full_recheck;
    let do_recheck = req.upgrade || full_recheck || due_auto;

    if !do_recheck {
        let fallback = built_strict.clone().or_else(|| built_any.clone());
        if let Some(res) = keep_old(cached_portrait.clone(), fallback, recovered_cache.clone()) {
            return Ok(res);
        }
    }

    let transitional = sidecar_now
        .as_ref()
        .is_some_and(|s| s.provider == "Recovered");
    let cur = if !has_working || transitional {
        6
    } else {
        sidecar_now
            .as_ref()
            .map(recheck::current_tier_of)
            .unwrap_or(6)
    };
    let tiers = recheck::tiers_to_try(cur, full_recheck, transitional);

    let any_transient = Cell::new(false);
    let mut wrapped = |url: &str| {
        let r = fetch(url);
        if let Err(kind) = r {
            if kind.is_transient() {
                any_transient.set(true);
            }
        }
        r
    };

    for tier in tiers {
        let found = match tier {
            2 => try_tier2_portrait(req, expected_key, &mut wrapped).is_some(),
            3 => req
                .base
                .as_ref()
                .is_some_and(|b| try_tier3_base(req, b, &mut wrapped).is_some()),
            4 | 5 => try_built_tier(req, expected_key, tier, &mut wrapped),
            _ => false,
        };
        if found {
            if tier <= 3 {
                recheck::record_success(dir, req.stem);
            } else {
                recheck::record_built(dir, req.stem, tier, any_transient.get());
            }
            if let Ok(mut res) = finish_result(dir, req.stem) {
                if tier >= 4 && any_transient.get() {
                    res.retryable = true;
                }
                return Ok(res);
            }
        }
    }

    // Recheck found nothing: keep the existing portrait / built poster / Recovered art.
    if has_working {
        recheck::record_keep_old(dir, req.stem, any_transient.get() || transitional);
        let mut res = keep_old(cached_portrait, built_any, recovered_cache)
            .ok_or_else(|| "cached art lookup failed".to_owned())?;
        if (any_transient.get() || transitional) && res.tier >= 4 && !res.manual {
            res.retryable = true;
        }
        return Ok(res);
    }

    // No working art at all: tier 6 icon poster (recorded retryable on transient failures).
    let built6 = build_tier6_poster(
        dir,
        req.stem,
        expected_key,
        req.icon_png.as_deref(),
        req.theme_color,
        req.base.as_ref().map(|b| b.name).unwrap_or(""),
    );
    if built6.is_some() {
        recheck::record_built(dir, req.stem, 6, any_transient.get());
        let mut res = finish_result(dir, req.stem)?;
        if any_transient.get() {
            res.retryable = true;
        }
        return Ok(res);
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
