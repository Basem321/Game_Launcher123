//! Offline tests for poster tiers 4–6, dark/empty measurement and
//! provenance rejection (no network).

use super::test_support::*;
use super::*;
use crate::artwork_commands::cache;
use crate::artwork_poster_measure::{color_from_hex, measure_visible_content};
use crate::artwork_provenance::{purge_unprovenanced_sidecars, sidecar_provenance_ok};
use image::{DynamicImage, ImageBuffer, Rgba};
use std::collections::HashMap;

#[test]
fn tier4_builds_hero_logo_poster_when_no_portrait_exists() {
    let dir = test_dir("tier4");
    let m = media();
    let hero =
        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/300/library_hero.jpg";
    let logo = "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/300/logo.png";
    let mut map = HashMap::new();
    map.insert(hero.to_owned(), textured(1000, 500, [70, 40, 90]));
    map.insert(logo.to_owned(), logo_bytes());
    let mut fetch = fetch_from(map);
    let req = own_request(&dir, "hero", "steam:300", &m, "300");
    let res = resolve_poster(&req, &mut fetch).unwrap();
    assert_eq!(res.tier, 4);
    assert!(!res.show_title);
    let s = cache::read_sidecar(&dir, "hero").unwrap();
    assert_eq!(s.tier, 4);
    assert!(
        !s.logo_file.is_empty(),
        "logo original stored with the hero"
    );
    assert!(dir.join(&s.logo_file).is_file());
    thumb_rgba(&res.path);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tier5_banner_poster_skips_dark_empty_hero_and_lifts_dominant_color() {
    let dir = test_dir("tier5");
    let m = media();
    let base = "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/400/";
    let mut map = HashMap::new();
    map.insert(format!("{base}library_hero.jpg"), dark_empty_bytes());
    map.insert(format!("{base}logo.png"), logo_bytes());
    map.insert(format!("{base}header.jpg"), banner_bytes());
    let mut fetch = fetch_from(map);
    let req = own_request(&dir, "banner", "steam:400", &m, "400");
    let res = resolve_poster(&req, &mut fetch).unwrap();
    assert_eq!(
        res.tier, 5,
        "mostly-empty hero is skipped for the banner layout"
    );
    assert!(res.show_title, "tier 5 draws the title in HTML/CSS");
    let s = cache::read_sidecar(&dir, "banner").unwrap();
    assert_eq!(s.tier, 5);
    let dom = color_from_hex(&s.dominant_color).unwrap();
    assert!(
        dom.iter().copied().max().unwrap() >= 90,
        "dominant color lifted: {dom:?}"
    );
    let thumb = thumb_rgba(&res.path);
    let left = thumb.get_pixel(20, 50);
    let right = thumb.get_pixel(420, 50);
    assert!(
        left[1] > 150 && left[0] < 90,
        "sharp green banner top-left: {left:?}"
    );
    assert!(
        right[2] > 150 && right[0] < 90,
        "sharp blue banner top-right: {right:?}"
    );
    let bottom = thumb.get_pixel(220, 640);
    assert!(
        bottom[0].max(bottom[1]).max(bottom[2]) >= 90,
        "bottom gradient readable, not black: {bottom:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tier6_icon_poster_from_nothing_uses_theme_color_and_shows_title() {
    let dir = test_dir("tier6");
    let m = media();
    let mut fetch = fetch_from(HashMap::new());
    let mut req = own_request(&dir, "bare", "name:bare", &m, "");
    req.icon_png = Some(textured(128, 128, [230, 230, 240]));
    req.theme_color = [225, 29, 72];
    let res = resolve_poster(&req, &mut fetch).unwrap();
    assert_eq!(res.tier, 6);
    assert!(res.show_title);
    assert_eq!(res.provider, "Designed");
    let thumb = thumb_rgba(&res.path);
    let corner = thumb.get_pixel(4, 4);
    assert!(
        corner[0] > 60 && corner[0] > corner[1],
        "theme-colored background: {corner:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dark_detailed_art_is_accepted_while_dark_empty_art_is_rejected() {
    // Dark but detailed cover (Bloodborne-like): detail comes from local
    // pixel variation, never from mean brightness alone.
    let mut detailed = ImageBuffer::from_pixel(600, 900, Rgba([6u8, 6, 8, 255]));
    for y in 0..900u32 {
        for x in 0..600u32 {
            let v: u8 = if (x / 23 + y / 31) % 5 == 0 {
                120
            } else if (x * 3 + y) % 97 < 8 {
                70
            } else {
                5
            };
            detailed.put_pixel(x, y, Rgba([v, v, v.min(90), 255]));
        }
    }
    let dark_cover = DynamicImage::ImageRgba8(detailed);
    let m = measure_visible_content(&dark_cover);
    assert!(m.usable, "dark detailed cover must stay usable: {m:?}");
    assert!(
        m.detailed_ratio >= 0.12,
        "detail measured from variation: {m:?}"
    );

    // ~95% black banner with a tiny speck: rejected before tiers 4/5.
    let empty = image::load_from_memory(&dark_empty_bytes()).unwrap();
    let e = measure_visible_content(&empty);
    assert!(!e.usable, "mostly empty dark art must be skipped: {e:?}");
}

#[test]
fn unlinked_local_image_is_rejected_and_purged_but_manual_choice_is_kept() {
    let dir = test_dir("prov");
    let art = dir.join("artwork");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(
        art.join("bad.json"),
        r#"{"version":3,"matchKey":"name:yharnam","originalFile":"bad.png","provider":"Local","sourceUrl":"","manual":false,"width":600,"height":900}"#,
    )
    .unwrap();
    std::fs::write(
        art.join("manual.json"),
        r#"{"version":3,"matchKey":"name:mine","originalFile":"m.png","provider":"Local","sourceUrl":"","manual":true,"width":600,"height":900}"#,
    )
    .unwrap();
    assert_eq!(purge_unprovenanced_sidecars(&dir), 1);
    assert!(
        !art.join("bad.json").exists(),
        "unlinked local sidecar purged"
    );
    assert!(
        art.join("manual.json").exists(),
        "explicit user choice kept"
    );

    let sidecar = |key: &str, url: &str, provider: &str| cache::ArtworkSidecar {
        match_key: key.into(),
        original_file: "x.png".into(),
        version: 3,
        source_url: url.into(),
        manual: false,
        width: 600,
        height: 900,
        artwork_type: "portrait".into(),
        provider: provider.into(),
        tier: 2,
        origin: String::new(),
        logo_file: String::new(),
        dominant_color: String::new(),
        inherited_from: String::new(),
        is_landscape: false,
    };
    assert!(
        !sidecar_provenance_ok(&sidecar("name:yharnam", "", "Local"), &[]),
        "no matched ID + no allowlisted URL is rejected"
    );
    let steam = sidecar(
        "steam:620",
        "https://cdn.akamai.steamstatic.com/steam/apps/620/library_600x900.jpg",
        "Steam",
    );
    assert!(sidecar_provenance_ok(&steam, &["620".to_owned()]));
    assert!(
        !sidecar_provenance_ok(&steam, &["999".to_owned()]),
        "foreign Steam AppID rejected"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tier_order_three_beats_four_four_beats_five_five_beats_six() {
    let dir = test_dir("tier-order");
    let cdn = |app: &str, file: &str| {
        format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{app}/{file}")
    };
    // Tier 3 (base portrait) wins even when own hero+logo (tier 4) also resolve.
    let mut base_media = media();
    base_media.cover_url = "https://images.igdb.com/igdb/image/upload/t_cover_big/base.jpg".into();
    let mut map34 = HashMap::new();
    map34.insert(
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/base.jpg".to_owned(),
        portrait_bytes(),
    );
    map34.insert(
        cdn("999", "library_hero.jpg"),
        textured(1000, 500, [70, 40, 90]),
    );
    map34.insert(cdn("999", "logo.png"), logo_bytes());
    map34.insert(cdn("999", "header.jpg"), banner_bytes());
    let base = BaseArtInput {
        name: "Base",
        match_key: "steam:200",
        art_app_id: "200",
        media: &base_media,
        browse: None,
        cached_portrait: None,
    };
    let own = media();
    let mut req = own_request(&dir, "ord34", "steam:999", &own, "999");
    req.base = Some(base);
    let res34 = resolve_poster(&req, &mut fetch_from(map34)).unwrap();
    assert_eq!(res34.tier, 3, "tier 3 base portrait beats tier 4 hero+logo");
    assert_eq!(res34.inherited_from, "Base");

    // Tier 4 (usable hero + logo) wins over a usable tier 5 banner.
    let mut map45 = HashMap::new();
    map45.insert(
        cdn("888", "library_hero.jpg"),
        textured(1000, 500, [70, 40, 90]),
    );
    map45.insert(cdn("888", "logo.png"), logo_bytes());
    map45.insert(cdn("888", "header.jpg"), banner_bytes());
    let req45 = own_request(&dir, "ord45", "steam:888", &own, "888");
    let res45 = resolve_poster(&req45, &mut fetch_from(map45)).unwrap();
    assert_eq!(res45.tier, 4, "tier 4 hero+logo beats tier 5 banner");
    assert!(!res45.show_title);

    // Tier 5 (banner) wins over tier 6 (icon) when no portrait/hero+logo exists.
    let mut map56 = HashMap::new();
    map56.insert(cdn("777", "header.jpg"), banner_bytes());
    let req56 = own_request(&dir, "ord56", "steam:777", &own, "777");
    let res56 = resolve_poster(&req56, &mut fetch_from(map56)).unwrap();
    assert_eq!(res56.tier, 5, "tier 5 banner beats tier 6 icon poster");
    assert!(res56.show_title);
    let _ = std::fs::remove_dir_all(&dir);
}
