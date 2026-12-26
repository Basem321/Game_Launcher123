//! Production wiring between `get_card_artwork` and the 6-tier poster engine.
//! Tests exercise `artwork_poster::resolve_poster` directly with mock fetchers.

use crate::artwork_commands::cache;
use crate::artwork_poster::{resolve_poster, BaseArtInput, PosterRequest};
use crate::artwork_poster_builders::PosterResult;
use crate::artwork_poster_measure::color_from_hex;
use crate::artwork_poster_sources::valid_steam_id;
use crate::artwork_poster_tiers::base_cached_portrait;
use crate::artwork_provenance::sidecar_provenance_ok;
use crate::companion_store::BaseRef;
use radial_media::models::MediaResult;
use radial_media::steam_queue::{SteamBrowseAssets, SteamRequestQueue};
use std::path::Path;

fn has_hashed_portrait(media: &MediaResult) -> bool {
    media
        .portrait_candidates
        .iter()
        .any(|c| c.url.contains("/store_item_assets/"))
        || media.cover_url.contains("/store_item_assets/")
}

fn browse_for(app_id: &str) -> Option<SteamBrowseAssets> {
    if !valid_steam_id(app_id) {
        return None;
    }
    SteamRequestQueue::global()
        .fetch_browse_assets_live(app_id)
        .ok()
        .flatten()
}

/// Existing portrait sidecar matchKey (a matched provider ID) is reused when it
/// is provenance-valid and not contradicted by the current resolver IDs, so a
/// noisy media cache row for a base game never orphans this game's own cover.
fn compatible_own_match_key(
    dir: &Path,
    stem: &str,
    computed: String,
    own_media: &MediaResult,
    own_steam_app_id: &str,
) -> String {
    let Some(s) = cache::read_sidecar(dir, stem) else {
        return computed;
    };
    if s.manual || s.is_landscape || s.tier >= 4 {
        return computed;
    }
    let ids = [own_steam_app_id.to_owned(), own_media.app_id.clone()];
    if !sidecar_provenance_ok(&s, &ids) {
        return computed;
    }
    let mk = s.match_key.trim();
    let consistent = if let Some(id) = mk.strip_prefix("sgdb:") {
        own_media.steam_grid_db_game_id.trim().is_empty()
            || own_media.steam_grid_db_game_id.trim() == id
    } else if let Some(id) = mk.strip_prefix("igdb:") {
        own_media.igdb_game_id.trim().is_empty() || own_media.igdb_game_id.trim() == id
    } else if let Some(id) = mk.strip_prefix("steam:") {
        !own_media.app_id.trim().is_empty() && own_media.app_id.trim() == id
    } else {
        false
    };
    if consistent {
        mk.to_owned()
    } else {
        computed
    }
}

fn exe_icon_for(
    library: &[radial_core::models::DetectedGame],
    unique_id: &str,
    name: &str,
) -> Option<Vec<u8>> {
    let game = library
        .iter()
        .find(|g| g.unique_id.eq_ignore_ascii_case(unique_id))
        .or_else(|| library.iter().find(|g| g.name.eq_ignore_ascii_case(name)))?;
    let path = if !game.exe_path.trim().is_empty() {
        game.exe_path.trim()
    } else {
        game.launch_target.trim()
    };
    crate::icon_commands::icon_png_bytes_for_path(path)
}

fn theme_accent_color() -> [u8; 3] {
    color_from_hex(&crate::legacy_theme::LegacyUiTheme::load().accent).unwrap_or([225, 29, 72])
}

pub(crate) fn resolve_card_poster_production(
    dir: &Path,
    stem: &str,
    unique_id: &str,
    name: &str,
    steam_app_id: &str,
    upgrade: bool,
    recheck: bool,
) -> Result<PosterResult, String> {
    let root = crate::launcher_settings::data_dir();
    let library = crate::companion_commands::library_games_in(&root);
    let links = crate::companion_store::compute_links_in(
        &root,
        &library,
        true,
        &crate::companion_commands::steam_exact_online_title,
    );

    let cache_map =
        radial_media::cache::load_media_cache_raw(&root.join("Cache").join("cache.json"));
    let own_media = cache_map.get(unique_id).cloned().unwrap_or_else(|| {
        crate::media_commands::resolve_own_card_media_sync(unique_id, name, steam_app_id)
    });
    let computed_key = cache::match_key_for(unique_id, name, steam_app_id, &own_media);
    let own_key = compatible_own_match_key(dir, stem, computed_key, &own_media, steam_app_id);

    let manual_sidecar = cache::read_sidecar(dir, stem).is_some_and(|s| s.manual);
    let user_chose_art = manual_sidecar
        || local_groups_art_present(name)
        || crate::artwork_commands::override_artwork_match_in(&root, unique_id).is_some();

    let base_ref: Option<BaseRef> = if user_chose_art {
        None
    } else if let Some(info) = links.get(unique_id) {
        Some(BaseRef {
            unique_id: info.base_unique_id.clone(),
            name: info.base_name.clone(),
            steam_app_id: info.base_steam_app_id.clone(),
            in_library: info.in_library,
        })
    } else {
        crate::companion_store::demo_base_in(
            &root,
            unique_id,
            name,
            &library,
            true,
            &crate::companion_commands::steam_exact_online_title,
        )
    };

    let mut base_media_storage = None;
    let mut base_key_storage = String::new();
    let mut base_art_app_id_storage = String::new();
    let mut base_cached = None;
    if let Some(b) = &base_ref {
        let bm = if b.in_library {
            cache_map.get(&b.unique_id).cloned().unwrap_or_else(|| {
                crate::media_commands::resolve_own_card_media_sync(
                    &b.unique_id,
                    &b.name,
                    &b.steam_app_id,
                )
            })
        } else {
            crate::media_commands::resolve_own_card_media_sync(
                &b.unique_id,
                &b.name,
                &b.steam_app_id,
            )
        };
        base_key_storage = cache::match_key_for(&b.unique_id, &b.name, &b.steam_app_id, &bm);
        base_art_app_id_storage = if !b.steam_app_id.trim().is_empty() {
            b.steam_app_id.trim().to_owned()
        } else {
            bm.app_id.trim().to_owned()
        };
        base_cached = base_cached_portrait(dir, b, &bm);
        base_media_storage = Some(bm);
    }

    // Skip browse HTTP when a valid cached poster is served without fetching.
    let base_key = base_key_storage.as_str();
    let expected_key = if base_ref.is_some() {
        base_key
    } else {
        own_key.as_str()
    };
    let mut allowed_ids = vec![steam_app_id.to_owned(), own_media.app_id.clone()];
    if let Some(bm) = &base_media_storage {
        allowed_ids.push(base_art_app_id_storage.clone());
        allowed_ids.push(bm.app_id.clone());
    }
    let auto_due = crate::artwork_poster_recheck::auto_recheck_due(
        dir,
        stem,
        crate::artwork_poster_recheck::now_ms(),
    );
    let cache_short_circuits = !recheck
        && !auto_due
        && cache::read_sidecar(dir, stem).is_some_and(|s| {
            sidecar_provenance_ok(&s, &allowed_ids)
                && s.match_key == expected_key
                && s.provider != "Recovered"
                && (s.manual || (s.tier < 4 && !s.is_landscape) || (s.tier >= 4 && !upgrade))
        });

    let own_art_app_id = if !steam_app_id.trim().is_empty() {
        steam_app_id.trim().to_owned()
    } else {
        own_media.app_id.trim().to_owned()
    };
    let browse_own: Option<SteamBrowseAssets> =
        if !cache_short_circuits && !has_hashed_portrait(&own_media) {
            browse_for(&own_art_app_id)
        } else {
            None
        };
    let browse_base: Option<SteamBrowseAssets> =
        if !cache_short_circuits && !base_art_app_id_storage.is_empty() {
            browse_for(&base_art_app_id_storage)
        } else {
            None
        };

    let base_input = match (&base_ref, &base_media_storage) {
        (Some(b), Some(bm)) => Some(BaseArtInput {
            name: &b.name,
            match_key: expected_key,
            art_app_id: &base_art_app_id_storage,
            media: bm,
            browse: browse_base.as_ref(),
            cached_portrait: base_cached.clone(),
        }),
        _ => None,
    };

    let manual_path = crate::artwork_commands::local_groups_art_path(name);
    let own_banner = if base_input.is_none() {
        crate::artwork_local::own_banner_for_game(unique_id, name)
    } else {
        None
    };
    let icon_png = if cache_short_circuits {
        None
    } else {
        exe_icon_for(&library, unique_id, name)
    };
    let mut fetch = |url: &str| {
        crate::artwork_commands::safe_download_image_classified(url).map_err(|f| {
            crate::artwork_log::log_candidate(
                dir,
                stem,
                0,
                &crate::artwork_poster_sources::provider_label("", url),
                url,
                &format!("http_error: {} ({})", f.kind.label(), f.detail),
            );
            f.kind
        })
    };

    resolve_poster(
        &PosterRequest {
            dir,
            stem,
            own_match_key: &own_key,
            own_steam_app_id: steam_app_id,
            own_media: &own_media,
            browse_own: browse_own.as_ref(),
            base: base_input,
            manual_art: manual_path.as_ref(),
            own_banner,
            icon_png,
            theme_color: theme_accent_color(),
            upgrade,
            recheck,
        },
        &mut fetch,
    )
}

fn local_groups_art_present(name: &str) -> bool {
    crate::artwork_commands::local_groups_art_path(name).is_some()
}

#[cfg(test)]
#[path = "artwork_poster_test_support.rs"]
pub(crate) mod test_support;

#[cfg(test)]
#[path = "artwork_poster_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "artwork_poster_measure_tests.rs"]
mod measure_tests;

#[cfg(test)]
#[path = "artwork_poster_recheck_tests.rs"]
mod recheck_tests;

#[cfg(test)]
#[path = "friend_benchmark_tests.rs"]
mod friend_benchmark_tests;
