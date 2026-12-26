use super::*;
use std::path::PathBuf;

fn fixture(name: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/media")
        .join(name);
    let raw = std::fs::read_to_string(&path).expect("fixture readable");
    serde_json::from_str(&raw).expect("fixture JSON")
}

fn wide_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = vec![0u8; 600];
    bytes[..7].copy_from_slice(&[0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08]);
    bytes[7..9].copy_from_slice(&height.to_be_bytes());
    bytes[9..11].copy_from_slice(&width.to_be_bytes());
    bytes[11] = 0x03;
    bytes
}

#[test]
fn golden_steam_ladder_order_matches_fixture() {
    let golden = fixture("steam_ladder_golden.json");
    let app_id = golden["appId"].as_str().unwrap();
    let store = parse_store_media(&golden["storeResponse"].to_string());
    let ladder = steam_wide_ladder(app_id, &store);
    let urls: Vec<&str> = ladder.iter().map(|(_, url)| url.as_str()).collect();
    let expected: Vec<&str> = golden["expectedLadder"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(urls, expected);
    assert!(urls[0].ends_with("/library_hero.jpg"));
    assert!(urls.last().unwrap().ends_with("/header.jpg"));
    // Screenshots are capped at the first three, then background_raw.
    let screenshot_count = urls
        .iter()
        .filter(|u| u.contains("/store_item_assets/") && u.contains("/ss_"))
        .count();
    assert_eq!(screenshot_count, 3);
    assert!(urls
        .iter()
        .any(|u| u.ends_with("page_bg_generated_v6b.jpg")));
    assert!(urls.iter().any(|u| u.contains("page_bg_raw.jpg")));
}

#[test]
fn store_parser_ignores_non_steam_hosts_and_failed_responses() {
    let store = parse_store_media(
        r#"{"data":{"screenshots":[{"path_full":"https://evil.example/x.jpg"},
        {"path_full":"https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/900001/ss_a.1920x1080.jpg"}],
        "background_raw":"http://shared.akamai.steamstatic.com/insecure.jpg"}}"#,
    );
    let ladder = steam_wide_ladder("900001", &store);
    let urls: Vec<&str> = ladder.iter().map(|(_, u)| u.as_str()).collect();
    assert!(!urls.iter().any(|u| u.contains("evil.example")));
    assert!(!urls.iter().any(|u| u.starts_with("http://")));
    assert!(urls.iter().any(|u| u.ends_with("ss_a.1920x1080.jpg")));
    assert_eq!(
        parse_store_media(r#"{"900001":{"success":false}}"#),
        StoreMedia::default()
    );
    // AppID 480 / non-numeric never produce CDN URLs.
    assert!(steam_wide_ladder("480", &StoreMedia::default()).is_empty());
    assert!(steam_wide_ladder("abc", &StoreMedia::default()).is_empty());
}

#[test]
fn portrait_ladder_and_logo_use_expected_assets() {
    let ladder = steam_portrait_ladder("900001");
    let files: Vec<&str> = ladder
        .iter()
        .map(|(_, u)| u.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(
        files,
        vec!["library_600x900.jpg", "capsule_616x353.jpg", "header.jpg"]
    );
    assert!(steam_logo_url("900001").unwrap().ends_with("/logo.png"));
    assert!(steam_portrait_ladder("0480").is_empty());
}

#[test]
fn hashed_browse_portrait_urls_precede_legacy_steam_capsule() {
    let assets = radial_media::steam_queue::SteamBrowseAssets {
        library_capsule_2x: Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/2406770/h/library_capsule_2x.jpg".to_owned()),
        library_capsule: Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/2406770/h/library_capsule.jpg".to_owned()),
        ..Default::default()
    };
    let ladder = steam_portrait_ladder_with_assets("2406770", Some(&assets));
    assert!(ladder[0].1.ends_with("/h/library_capsule_2x.jpg"));
    assert!(ladder[1].1.ends_with("/h/library_capsule.jpg"));
    assert!(ladder[2].1.ends_with("/library_600x900.jpg"));
}

#[test]
fn wide_validation_checks_magic_dimensions_and_ratio() {
    assert_eq!(
        validate_wide_bytes(&wide_jpeg(1920, 1080)),
        Ok((1920, 1080))
    );
    assert_eq!(validate_wide_bytes(&wide_jpeg(1280, 720)), Ok((1280, 720)));
    assert_eq!(
        validate_wide_bytes(&wide_jpeg(600, 900)),
        Err(RetryKind::InvalidImage)
    );
    assert_eq!(
        validate_wide_bytes(&wide_jpeg(1024, 576)),
        Err(RetryKind::InvalidImage)
    );
    assert_eq!(
        validate_wide_bytes(b"<html>not an image</html>"),
        Err(RetryKind::InvalidImage)
    );
    assert_eq!(validate_wide_bytes(&[]), Err(RetryKind::InvalidImage));
}

#[test]
fn pick_first_wide_skips_404_and_invalid_then_takes_next_valid() {
    let ladder = vec![
        (
            "Steam library hero",
            "https://cdn.example.invalid/hero.jpg".to_owned(),
        ),
        (
            "Steam screenshot",
            "https://cdn.example.invalid/shot.jpg".to_owned(),
        ),
        (
            "Steam header",
            "https://cdn.example.invalid/header.jpg".to_owned(),
        ),
    ];
    let mut fetch = |url: &str| {
        if url.ends_with("hero.jpg") {
            Err((RetryKind::NotFound, None))
        } else if url.ends_with("shot.jpg") {
            Ok(b"<html>blocked</html>".to_vec())
        } else {
            Ok(wide_jpeg(1600, 900))
        }
    };
    let (source, url, bytes, dims) = pick_first_wide(&ladder, &mut fetch).unwrap();
    assert_eq!(source, "Steam header");
    assert!(url.ends_with("header.jpg"));
    assert_eq!(dims, (1600, 900));
    assert_eq!(bytes.len(), 600);
}

#[test]
fn pick_first_wide_prefers_transient_failure_over_not_found() {
    let ladder = vec![
        (
            "Steam library hero",
            "https://cdn.example.invalid/hero.jpg".to_owned(),
        ),
        (
            "Steam header",
            "https://cdn.example.invalid/header.jpg".to_owned(),
        ),
    ];
    let mut fetch = |url: &str| {
        if url.ends_with("hero.jpg") {
            Err((RetryKind::NotFound, None))
        } else {
            Err((RetryKind::RateLimited, Some("120".to_owned())))
        }
    };
    let (kind, retry_after) = pick_first_wide(&ladder, &mut fetch).unwrap_err();
    assert_eq!(kind, RetryKind::RateLimited);
    assert_eq!(retry_after.as_deref(), Some("120"));
}

#[test]
fn hundred_game_404_fixture_never_uses_short_backoff_for_transient_errors() {
    use crate::artwork_queue::{is_backing_off, next_retry_at_ms, NOT_FOUND_TTL_MS};
    let fixture = fixture("steam_404_100_games.json");
    let games = fixture["games"].as_array().unwrap();
    assert_eq!(games.len(), 100);
    let mut checked = 0;
    for game in games {
        let app_id = game["appId"].as_str().unwrap();
        let ladder = steam_wide_ladder(app_id, &StoreMedia::default());
        assert!(!ladder.is_empty());
        let mut fetch = |_url: &str| Err((RetryKind::NotFound, None));
        let (kind, _) = pick_first_wide(&ladder, &mut fetch).unwrap_err();
        assert_eq!(kind, RetryKind::NotFound);
        let now = 1_700_000_000_000u64;
        let next = next_retry_at_ms(now, 1, kind, None);
        assert_eq!(next - now, NOT_FOUND_TTL_MS);
        assert!(is_backing_off(next, now + 60_000));
        // A transient 429 on the same game must NOT get the 24h cache.
        let limited = next_retry_at_ms(now, 1, RetryKind::RateLimited, Some("60"));
        assert!(limited - now <= 60_000);
        assert!(!is_backing_off(limited, now + 60_000));
        checked += 1;
    }
    assert_eq!(checked, 100);
}
