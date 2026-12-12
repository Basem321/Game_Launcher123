use super::sgdb::{select_grid_url, unique_strict_match_id};
use super::*;

#[test]
fn steam_capsule_rejects_spacewar_and_non_numeric_ids() {
    assert!(steam_capsule_url("480").is_none());
    assert!(steam_capsule_url("0480").is_none());
    assert!(steam_capsule_url("").is_none());
    assert!(steam_capsule_url("abc").is_none());
    assert_eq!(
        steam_capsule_url(" 1245620 ").as_deref(),
        Some("https://cdn.akamai.steamstatic.com/steam/apps/1245620/library_600x900.jpg")
    );
}

#[test]
fn image_validation_uses_magic_bytes_and_rejects_small_payloads() {
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0];
    jpeg.resize(1024, 0);
    assert_eq!(image_extension(&jpeg), Some("jpg"));
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.resize(1024, 0);
    assert_eq!(image_extension(&png), Some("png"));
    let mut webp = b"RIFF".to_vec();
    webp.extend_from_slice(&[0; 4]);
    webp.extend_from_slice(b"WEBP");
    webp.resize(1024, 0);
    assert_eq!(image_extension(&webp), Some("webp"));
    assert_eq!(image_extension(b"<html>not an image</html>"), None);
    assert_eq!(image_extension(&[0xff, 0xd8, 0xff]), None);
}

#[test]
fn grid_selection_prefers_portrait_near_two_thirds() {
    let candidates = vec![
        ("wide.jpg".to_owned(), 1920, 620, 10.0),
        ("thin.jpg".to_owned(), 300, 900, 1.0),
        ("portrait.jpg".to_owned(), 600, 900, 0.5),
        ("tiny.jpg".to_owned(), 100, 150, 9.0),
    ];
    assert_eq!(
        select_grid_url(&candidates).as_deref(),
        Some("portrait.jpg")
    );
    assert_eq!(select_grid_url(&candidates[..1]), None);
}

#[test]
fn sgdb_strict_match_rejects_editions_and_ambiguity() {
    let results = vec![
        ("Elden Ring".to_owned(), 1u64),
        ("Elden Ring Remastered".to_owned(), 2u64),
        ("ELDEN RING".to_owned(), 1u64),
    ];
    // Exact (case/punctuation-insensitive) match, duplicates of the
    // same id are fine.
    assert_eq!(unique_strict_match_id(&results, "elden ring"), Some(1));
    assert_eq!(unique_strict_match_id(&results, "Elden Ring!"), Some(1));
    // Edition variants never match the base title.
    assert_eq!(
        unique_strict_match_id(&results, "Elden Ring Remastered"),
        Some(2)
    );
    assert_eq!(unique_strict_match_id(&results, "Elden Ring 2"), None);
    assert_eq!(unique_strict_match_id(&results, "Dark Souls"), None);
    // Two distinct ids for the same strict title = ambiguous.
    let ambiguous = vec![("Hades".to_owned(), 10u64), ("Hades".to_owned(), 20u64)];
    assert_eq!(unique_strict_match_id(&ambiguous, "Hades"), None);
    assert_eq!(unique_strict_match_id(&[], "Hades"), None);
}

#[test]
fn steam_header_url_validates_appid_like_capsule() {
    assert!(steam_header_url("480").is_none());
    assert!(steam_header_url("0480").is_none());
    assert!(steam_header_url("").is_none());
    assert_eq!(
        steam_header_url("570").as_deref(),
        Some("https://cdn.akamai.steamstatic.com/steam/apps/570/header.jpg")
    );
}

#[test]
fn negative_cache_skip_rules() {
    let hour = 3_600_000u64;
    let day = 24 * hour;
    let t0 = 1_000_000_000_000u64;
    // Fresh failure, same key configuration: skip.
    assert!(should_skip_retry(t0, false, false, t0 + hour));
    assert!(should_skip_retry(t0, true, true, t0 + day - 1));
    // Key added/removed since the failure: retry (new source available).
    assert!(!should_skip_retry(t0, false, true, t0 + hour));
    assert!(!should_skip_retry(t0, true, false, t0 + hour));
    // Expired record: retry.
    assert!(!should_skip_retry(t0, false, false, t0 + day));
    assert!(!should_skip_retry(t0, false, false, t0 + 30 * day));
    // Malformed/future records never skip.
    assert!(!should_skip_retry(0, false, false, t0));
    assert!(!should_skip_retry(t0 + hour, false, false, t0));
}

#[test]
fn cache_stem_is_stable_and_case_insensitive() {
    assert_eq!(cache_stem("Steam:123"), cache_stem("steam:123"));
    assert_ne!(cache_stem("Game A"), cache_stem("Game B"));
    assert_eq!(cache_stem("Game A").len(), 16);
}
