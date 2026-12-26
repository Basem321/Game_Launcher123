//! Offline tests for poster pipeline tiers 1–3, upgrade rechecks and
//! keep-old-on-failure behavior (no network).

use super::test_support::*;
use super::*;
use crate::artwork_commands::cache;
use std::collections::HashMap;

#[test]
fn tier1_manual_choice_wins_and_is_never_auto_replaced() {
    let dir = test_dir("tier1");
    let manual_path = dir.join("manual.png");
    std::fs::write(&manual_path, textured(300, 450, [200, 80, 40])).unwrap();
    let m = media();
    let mut req = own_request(&dir, "g", "steam:100", &m, "100");
    req.manual_art = Some(&manual_path);
    let mut fetch = fetch_from(HashMap::new());
    let res = resolve_poster(&req, &mut fetch).unwrap();
    assert_eq!(res.tier, 1);
    assert!(res.manual);
    // Upgrade recheck never replaces an explicit user choice.
    let mut req2 = own_request(&dir, "g", "steam:100", &m, "100");
    req2.upgrade = true;
    let res2 = resolve_poster(&req2, &mut fetch).unwrap();
    assert_eq!(res2.tier, 1);
    assert_eq!(res2.path, res.path);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tier2_real_portrait_wins_over_base_art_and_serves_offline() {
    let dir = test_dir("tier2");
    let mut own = media();
    own.cover_url = "https://images.igdb.com/igdb/image/upload/t_cover_big/own.jpg".into();
    let mut base_media = media();
    base_media.cover_url = "https://images.igdb.com/igdb/image/upload/t_cover_big/base.jpg".into();
    let mut map = HashMap::new();
    for url in [
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/own.jpg",
        "https://images.igdb.com/igdb/image/upload/t_cover_big/own.jpg",
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/base.jpg",
        "https://images.igdb.com/igdb/image/upload/t_cover_big/base.jpg",
    ] {
        map.insert(url.to_owned(), portrait_bytes());
    }
    let mut fetch = fetch_from(map);
    let base = BaseArtInput {
        name: "Base",
        match_key: "steam:200",
        art_app_id: "200",
        media: &base_media,
        browse: None,
        cached_portrait: None,
    };
    let mut req = own_request(&dir, "g", "igdb:111", &own, "");
    req.base = Some(base);
    let res = resolve_poster(&req, &mut fetch).unwrap();
    assert_eq!(res.tier, 2, "own real portrait beats inherited base art");
    assert!(res.inherited_from.is_empty());
    assert_eq!(res.provider, "IGDB");
    let s = cache::read_sidecar(&dir, "g").unwrap();
    assert_eq!((s.tier, s.match_key.as_str()), (2, "steam:200"));
    thumb_rgba(&res.path);
    // Second call serves the cached portrait offline (empty fetch map).
    let mut offline = fetch_from(HashMap::new());
    let again = resolve_poster(&req, &mut offline).unwrap();
    assert_eq!(again.tier, 2);
    assert_eq!(again.path, res.path);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tier3_companion_inherits_base_portrait_after_strict_match() {
    let dir = test_dir("tier3");
    let own = media();
    let mut base_media = media();
    base_media.cover_url = "https://images.igdb.com/igdb/image/upload/t_cover_big/base.jpg".into();
    let mut map = HashMap::new();
    for url in [
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/base.jpg",
        "https://images.igdb.com/igdb/image/upload/t_cover_big/base.jpg",
    ] {
        map.insert(url.to_owned(), portrait_bytes());
    }
    let mut fetch = fetch_from(map);
    let base = BaseArtInput {
        name: "Bloodborne",
        match_key: "steam:200",
        art_app_id: "200",
        media: &base_media,
        browse: None,
        cached_portrait: None,
    };
    let mut req = own_request(&dir, "comp", "name:yharnam", &own, "");
    req.base = Some(base);
    let res = resolve_poster(&req, &mut fetch).unwrap();
    assert_eq!(res.tier, 3);
    assert_eq!(res.inherited_from, "Bloodborne");
    assert!(!res.show_title);
    let s = cache::read_sidecar(&dir, "comp").unwrap();
    assert_eq!(s.tier, 3);
    assert_eq!(s.match_key, "steam:200");
    assert_eq!(s.inherited_from, "Bloodborne");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn upgrade_replaces_built_poster_with_portrait_and_keeps_it_when_offline() {
    let dir = test_dir("upgrade");
    let own = media();
    let base = "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/500/";
    let mut map = HashMap::new();
    map.insert(format!("{base}header.jpg"), banner_bytes());
    let mut fetch = fetch_from(map.clone());
    let req = own_request(&dir, "up", "steam:500", &own, "500");
    let built = resolve_poster(&req, &mut fetch).unwrap();
    assert_eq!(built.tier, 5);

    // Upgrade recheck with every fetch failing keeps the built poster untouched.
    let mut req_up = own_request(&dir, "up", "steam:500", &own, "500");
    req_up.upgrade = true;
    let mut offline = fetch_from(HashMap::new());
    let kept = resolve_poster(&req_up, &mut offline).unwrap();
    assert_eq!(kept.tier, 5);
    assert_eq!(kept.path, built.path);

    // A later run that finds a real portrait replaces the built poster automatically.
    let mut own_later = own.clone();
    own_later.cover_url = "https://images.igdb.com/igdb/image/upload/t_cover_big/later.jpg".into();
    for url in [
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/later.jpg",
        "https://images.igdb.com/igdb/image/upload/t_cover_big/later.jpg",
    ] {
        map.insert(url.to_owned(), portrait_bytes());
    }
    let mut online = fetch_from(map);
    let mut req_later = own_request(&dir, "up", "steam:500", &own_later, "500");
    req_later.upgrade = true;
    let upgraded = resolve_poster(&req_later, &mut online).unwrap();
    assert_eq!(upgraded.tier, 2);
    assert!(!upgraded.show_title);
    let s = cache::read_sidecar(&dir, "up").unwrap();
    assert_eq!(s.tier, 2);
    thumb_rgba(&upgraded.path);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failed_fetch_keeps_existing_portrait_original_and_thumbnail() {
    let dir = test_dir("keep");
    let mut own = media();
    own.cover_url = "https://images.igdb.com/igdb/image/upload/t_cover_big/keep.jpg".into();
    let mut map = HashMap::new();
    for url in [
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/keep.jpg",
        "https://images.igdb.com/igdb/image/upload/t_cover_big/keep.jpg",
    ] {
        map.insert(url.to_owned(), portrait_bytes());
    }
    let mut fetch = fetch_from(map);
    let req = own_request(&dir, "keep", "igdb:700", &own, "");
    let first = resolve_poster(&req, &mut fetch).unwrap();
    assert_eq!(first.tier, 2);
    let sidecar_before = std::fs::read_to_string(dir.join("keep.json")).unwrap();
    let thumb_before = std::fs::read(&first.path).unwrap();

    let mut req_up = own_request(&dir, "keep", "igdb:700", &own, "");
    req_up.upgrade = true;
    let mut offline = fetch_from(HashMap::new());
    let kept = resolve_poster(&req_up, &mut offline).unwrap();
    assert_eq!(kept.tier, 2);
    assert_eq!(kept.path, first.path);
    assert_eq!(
        std::fs::read_to_string(dir.join("keep.json")).unwrap(),
        sidecar_before
    );
    assert_eq!(std::fs::read(&kept.path).unwrap(), thumb_before);
    let _ = std::fs::remove_dir_all(&dir);
}
