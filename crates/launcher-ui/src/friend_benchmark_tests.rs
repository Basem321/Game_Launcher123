//! Offline benchmark tests over the anonymized 155-game fixture
//! (`tests/fixtures/friend_library_benchmark.json`). No network access.

use crate::artwork_commands::cache;
use crate::artwork_poster::{resolve_poster, BaseArtInput};
use crate::artwork_poster_glue::test_support::{
    banner_bytes, own_request, portrait_bytes, test_dir,
};
use crate::artwork_queue::RetryKind;
use crate::library_commands::{game_visible, resolve_placeholder_display_name};
use radial_core::models::DetectedGame;
use radial_core::naming::{
    derive_title_from_folder, is_excluded_non_game_app, title_companion_match,
};
use radial_media::models::MediaResult;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct BenchFixture {
    games: Vec<DetectedGame>,
    cache: HashMap<String, MediaResult>,
}

fn load_fixture() -> BenchFixture {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/friend_library_benchmark.json"
    ))
    .expect("valid anonymized benchmark fixture")
}

#[test]
fn fake_server_all_urls_ok_produces_at_least_139_portrait_cards() {
    let fx = load_fixture();
    assert_eq!(fx.games.len(), 155);
    let dir = test_dir("bench-ok");
    let portrait = portrait_bytes();
    let banner = banner_bytes();
    let mut portraits = 0usize;
    let mut meta_kept = 0usize;

    for g in &fx.games {
        let Some(media) = fx.cache.get(&g.unique_id) else {
            continue;
        };
        if !media.title.is_empty() || media.has_image() {
            meta_kept += 1;
        }
        let stem = crate::artwork_commands::cache_stem(&g.unique_id);
        let mk = cache::match_key_for(&g.unique_id, &g.name, &g.steam_app_id, media);
        let req = own_request(&dir, &stem, &mk, media, &g.steam_app_id);
        let mut fetch = |url: &str| {
            let low = url.to_ascii_lowercase();
            if low.contains("header.jpg") || low.contains("library_hero") || low.contains("/hero/")
            {
                Ok(banner.clone())
            } else {
                Ok(portrait.clone())
            }
        };
        let res = resolve_poster(&req, &mut fetch).expect("poster resolves");
        if matches!(res.tier, 2 | 3) && !res.is_landscape {
            portraits += 1;
        }
    }
    assert!(
        meta_kept >= 139,
        "expected >=139 metadata entries kept, got {meta_kept}"
    );
    assert!(
        portraits >= 139,
        "expected >=139 portrait cards, got {portraits}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fake_server_injected_429_and_503_recovers_all_139_portrait_cards_on_retry() {
    let fx = load_fixture();
    let dir = test_dir("bench-retry");
    let portrait = portrait_bytes();
    let banner = banner_bytes();
    let mut first_pass_retryable = 0usize;
    let mut after_retry_portraits = 0usize;

    for (idx, g) in fx.games.iter().enumerate() {
        let Some(media) = fx.cache.get(&g.unique_id) else {
            continue;
        };
        let stem = crate::artwork_commands::cache_stem(&g.unique_id);
        let mk = cache::match_key_for(&g.unique_id, &g.name, &g.steam_app_id, media);
        let inject_transient = idx % 3 == 0;
        let req1 = own_request(&dir, &stem, &mk, media, &g.steam_app_id);
        let mut fetch1 = |url: &str| {
            if inject_transient {
                return Err(if idx % 2 == 0 {
                    RetryKind::RateLimited
                } else {
                    RetryKind::ServerError
                });
            }
            if url.to_ascii_lowercase().contains("header.jpg") {
                Ok(banner.clone())
            } else {
                Ok(portrait.clone())
            }
        };
        let r1 = resolve_poster(&req1, &mut fetch1).expect("first pass");
        if inject_transient {
            assert!(r1.retryable, "429/503 must stay retryable for {}", g.name);
            first_pass_retryable += 1;
        }
        // Retry pass once server recovers: upgrade must promote back to tier 2 portrait.
        let mut req2 = own_request(&dir, &stem, &mk, media, &g.steam_app_id);
        req2.upgrade = true;
        let mut fetch2 = |url: &str| {
            if url.to_ascii_lowercase().contains("header.jpg") {
                Ok(banner.clone())
            } else {
                Ok(portrait.clone())
            }
        };
        let r2 = resolve_poster(&req2, &mut fetch2).expect("retry pass");
        if matches!(r2.tier, 2 | 3) && !r2.is_landscape {
            after_retry_portraits += 1;
            assert!(!r2.retryable, "settled portrait is no longer retryable");
        }
    }
    assert!(first_pass_retryable > 0);
    assert!(
        after_retry_portraits >= 139,
        "expected >=139 portrait cards after retries, got {after_retry_portraits}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn short_names_non_games_synergy_and_companions_match_expectations() {
    let fx = load_fixture();
    let hidden = Vec::new();
    let find = |needle: &str| {
        fx.games
            .iter()
            .find(|g| g.name.eq_ignore_ascii_case(needle))
            .unwrap_or_else(|| panic!("missing {needle} in fixture"))
    };

    // Non-games hidden, TLauncher kept.
    assert!(!game_visible(find("Epic Games Launcher"), &hidden));
    assert!(!game_visible(find("EA"), &hidden));
    assert!(!game_visible(find("DaVinci Resolve"), &hidden));
    assert!(game_visible(find("TLauncher"), &hidden));
    assert!(!is_excluded_non_game_app(
        "Show in Folder",
        r"C:\Windows\explorer.exe",
        ""
    ));

    // appid_17520 displays Synergy.
    let syn = resolve_placeholder_display_name(find("appid_17520").clone(), &fx.cache);
    assert_eq!(syn.name, "Synergy");

    // Short names derive full folder titles.
    let expected = [
        ("sekiro", "Sekiro Shadows Die Twice"),
        ("P4G", "Persona 4 Golden"),
        ("P5S", "Persona 5 Strikers"),
        ("LOP", "Lies of P"),
        ("dmc HD", "Devil May Cry HD Collection"),
        ("DMC 4 Special", "Devil May Cry 4 Special Edition"),
        ("ASBR", "JoJos Bizarre Adventure All Star Battle R"),
        ("CarX", "CarX Drift Racing Online"),
    ];
    for (short, want) in expected {
        let g = find(short);
        assert_eq!(
            derive_title_from_folder(&g.name, &g.install_dir, &g.exe_path, None).as_deref(),
            Some(want),
            "{short}"
        );
    }

    // Companion matching & base art inheritance (offline).
    let yharnam = find("Yharnam Together: Bloodborne Seamless Co-op");
    let bb = find("Bloodborne");
    assert!(title_companion_match(&yharnam.name, &bb.name));
    let dir = test_dir("bench-companion");
    let bb_media = fx.cache.get(&bb.unique_id).expect("bloodborne cache");
    let empty = MediaResult::default();
    let stem = crate::artwork_commands::cache_stem(&yharnam.unique_id);
    let mut req = own_request(&dir, &stem, "name:yharnam", &empty, "");
    let bb_mk = cache::match_key_for(&bb.unique_id, &bb.name, &bb.steam_app_id, bb_media);
    req.base = Some(BaseArtInput {
        name: &bb.name,
        match_key: &bb_mk,
        art_app_id: &bb.steam_app_id,
        media: bb_media,
        browse: None,
        cached_portrait: None,
    });
    let mut fetch = |_url: &str| Ok(portrait_bytes());
    let res = resolve_poster(&req, &mut fetch).expect("companion inherits base portrait");
    assert_eq!(res.tier, 3);
    assert_eq!(res.inherited_from, "Bloodborne");
    // Fart Together Demo inherits orphan base Steam_5117550 portrait.
    let fart = find("Fart Together Demo");
    let fart_base = fx.cache.get("Steam_5117550").expect("Fart Together cache");
    let fstem = crate::artwork_commands::cache_stem(&fart.unique_id);
    let mut freq = own_request(&dir, &fstem, "steam:5208630", &empty, "5208630");
    freq.base = Some(BaseArtInput {
        name: "Fart Together",
        match_key: "steam:5117550",
        art_app_id: "5117550",
        media: fart_base,
        browse: None,
        cached_portrait: None,
    });
    let mut fetch_fart = |url: &str| {
        if url.contains("/5208630/") {
            Err(RetryKind::NotFound)
        } else {
            Ok(portrait_bytes())
        }
    };
    let fres = resolve_poster(&freq, &mut fetch_fart).expect("demo inherits base portrait");
    assert_eq!(fres.tier, 3);
    assert_eq!(fres.inherited_from, "Fart Together");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn banner_card_sets_show_title_even_for_tier4_without_logo() {
    let dir = test_dir("bench-banner-title");
    let stem = "banner-no-logo";
    let (orig, _) = cache::store_original(&dir, stem, &banner_bytes()).unwrap();
    let fname = orig.file_name().unwrap().to_str().unwrap().to_owned();
    let json = serde_json::json!({
        "version": 3, "matchKey": "steam:2194790", "originalFile": fname,
        "provider": "Steam", "sourceUrl": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/2194790/header.jpg",
        "artworkType": "landscape", "manual": false, "width": 460, "height": 215, "tier": 4
    });
    std::fs::write(dir.join(format!("{stem}.json")), json.to_string()).unwrap();
    let thumb = crate::artwork_commands::thumb::ensure_card_thumbnail(&dir, stem, &orig).unwrap();
    let res = crate::artwork_poster_builders::result_from_sidecar(&dir, stem, thumb).unwrap();
    assert!(
        res.show_title,
        "banner/logo-less tier-4 card must show its large title"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
