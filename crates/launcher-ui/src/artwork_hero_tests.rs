use super::*;
use crate::artwork_ladder::{parse_store_media, steam_wide_ladder};
use crate::artwork_queue::NOT_FOUND_TTL_MS;

fn wide_jpeg() -> Vec<u8> {
    let mut bytes = vec![0u8; 600];
    bytes[..7].copy_from_slice(&[0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08]);
    bytes[7..9].copy_from_slice(&900u16.to_be_bytes());
    bytes[9..11].copy_from_slice(&1600u16.to_be_bytes());
    bytes[11] = 0x03;
    bytes
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("radial-hero-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn store_json() -> String {
    r#"{"data":{"screenshots":[{"path_full":"https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/900001/ss_a.1920x1080.jpg"}],"background_raw":"https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/900001/page_bg_raw.jpg"}}"#
        .to_owned()
}

#[test]
fn hero_ladder_caches_first_valid_wide_and_skips_network_on_cache_hit() {
    let dir = temp_dir("cache");
    let mut calls = 0;
    let mut fetch_image = |url: &str| {
        calls += 1;
        if url.ends_with("library_hero.jpg") {
            Err((RetryKind::NotFound, None))
        } else {
            Ok(wide_jpeg())
        }
    };
    let path = resolve_hero_artwork_with(
        &dir,
        "stem1",
        "900001",
        &|_| Some(store_json()),
        &mut fetch_image,
        1_000_000,
    )
    .unwrap();
    assert!(Path::new(&path).is_file());
    assert!(path.ends_with("stem1.jpg"));
    let meta: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("hero/stem1.json")).unwrap())
            .unwrap();
    assert_eq!(meta["width"], 1600);
    assert_eq!(meta["height"], 900);
    assert_eq!(meta["source"], "Steam screenshot");
    assert!(!meta["url"].as_str().unwrap().contains('?'));
    assert!(!dir.join("hero/stem1.retry.json").exists());
    let before = calls;
    let mut fail_network = |_url: &str| panic!("network must not be used on cache hit");
    let again = resolve_hero_artwork_with(
        &dir,
        "stem1",
        "900001",
        &|_| None,
        &mut fail_network,
        2_000_000,
    )
    .unwrap();
    assert_eq!(again, path);
    assert_eq!(calls, before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rate_limit_uses_short_backoff_and_retry_after_then_caps() {
    let dir = temp_dir("backoff");
    let now = 10_000_000u64;
    let mut limited = |_url: &str| Err((RetryKind::RateLimited, Some("120".to_owned())));
    let err = resolve_hero_artwork_with(
        &dir,
        "stem2",
        "900001",
        &|_| Some(store_json()),
        &mut limited,
        now,
    )
    .unwrap_err();
    assert!(err.contains("rate_limited"));
    assert!(err.contains("120s"));
    let retry: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("hero/stem2.retry.json")).unwrap())
            .unwrap();
    assert_eq!(retry["nextAtMs"].as_u64().unwrap() - now, 120_000);
    assert_eq!(retry["longCache"], false);
    assert!(retry["nextAtMs"].as_u64().unwrap() - now < NOT_FOUND_TTL_MS);

    // During backoff no fetch happens at all.
    let mut unreachable = |_url: &str| panic!("must not fetch during backoff");
    let blocked = resolve_hero_artwork_with(
        &dir,
        "stem2",
        "900001",
        &|_| Some(store_json()),
        &mut unreachable,
        now + 60_000,
    )
    .unwrap_err();
    assert!(blocked.contains("backing off"));

    // After expiry, next failure advances to 5 minutes (attempt 2).
    let mut network = |_url: &str| Err((RetryKind::Network, None));
    resolve_hero_artwork_with(
        &dir,
        "stem2",
        "900001",
        &|_| Some(store_json()),
        &mut network,
        now + 120_000,
    )
    .unwrap_err();
    let retry: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("hero/stem2.retry.json")).unwrap())
            .unwrap();
    assert_eq!(retry["attempts"], 2);
    assert_eq!(
        retry["nextAtMs"].as_u64().unwrap() - (now + 120_000),
        5 * 60_000
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn not_found_may_long_cache_while_offline_first_run_does_not() {
    let dir = temp_dir("offline");
    let now = 20_000_000u64;
    let mut not_found = |_url: &str| Err((RetryKind::NotFound, None));
    resolve_hero_artwork_with(
        &dir,
        "stem3",
        "900001",
        &|_| Some(store_json()),
        &mut not_found,
        now,
    )
    .unwrap_err();
    let retry: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("hero/stem3.retry.json")).unwrap())
            .unwrap();
    assert_eq!(retry["nextAtMs"].as_u64().unwrap() - now, NOT_FOUND_TTL_MS);
    assert_eq!(retry["longCache"], true);

    // Offline first run: store fetch fails (None) and image fetch is a network error.
    let mut offline = |_url: &str| Err((RetryKind::Network, None));
    let err = resolve_hero_artwork_with(&dir, "stem4", "900001", &|_| None, &mut offline, now)
        .unwrap_err();
    assert!(err.contains("network"));
    let retry: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("hero/stem4.retry.json")).unwrap())
            .unwrap();
    assert_eq!(retry["nextAtMs"].as_u64().unwrap() - now, 2 * 60_000);
    assert_eq!(retry["longCache"], false);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_or_narrow_payloads_are_rejected_and_corrupt_cache_is_ignored() {
    let dir = temp_dir("invalid");
    let mut narrow = |_url: &str| Ok(wide_jpeg()[..0].to_vec());
    assert!(resolve_hero_artwork_with(
        &dir,
        "stem5",
        "900001",
        &|_| Some(store_json()),
        &mut narrow,
        1_000
    )
    .is_err());
    assert!(!dir.join("hero/stem5.json").exists());

    // A cached file that no longer validates as wide is ignored and refetched.
    std::fs::write(dir.join("hero/stem6.json"), r#"{"file":"stem6.jpg"}"#).unwrap();
    std::fs::write(dir.join("hero/stem6.jpg"), b"<html>gone</html>").unwrap();
    let mut ok = |_url: &str| Ok(wide_jpeg());
    let path = resolve_hero_artwork_with(
        &dir,
        "stem6",
        "900001",
        &|_| Some(store_json()),
        &mut ok,
        1_000,
    )
    .unwrap();
    assert!(Path::new(&path).is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_app_ids_are_rejected_without_network() {
    let dir = temp_dir("appid");
    let mut unreachable = |_url: &str| panic!("no fetch for invalid app id");
    assert!(resolve_hero_artwork_with(
        &dir,
        "stem7",
        "480",
        &|_| panic!("no store fetch for 480"),
        &mut unreachable,
        1_000
    )
    .is_err());
    assert!(resolve_hero_artwork_with(
        &dir,
        "stem7",
        "not-a-number",
        &|_| panic!("no store fetch"),
        &mut unreachable,
        1_000
    )
    .is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn own_banner_wide_jpeg_is_cached_as_local_hero_and_narrow_rejected() {
    let dir = temp_dir("local-banner");
    let game = dir.join("game");
    let art = game.join("launcher").join("art");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(game.join("BLauncher.exe"), b"exe").unwrap();
    std::fs::write(art.join("home-banner.jpg"), wide_jpeg()).unwrap();
    let target = game.join("BLauncher.exe");
    let path = super::local_hero::resolve_local_own_hero(&dir, "stemlocal", &target, 500)
        .expect("own banner wide hero");
    let path_buf = PathBuf::from(&path);
    assert!(path_buf.starts_with(dir.join("hero")));
    assert!(path_buf.is_file());
    let meta = std::fs::read_to_string(dir.join("hero/stemlocal.json")).unwrap();
    assert!(meta.contains("\"source\":\"Local\""), "{meta}");

    let narrow = dir.join("narrow");
    std::fs::create_dir_all(narrow.join("launcher").join("art")).unwrap();
    let mut png = vec![0u8; 33];
    png[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    png[12..16].copy_from_slice(b"IHDR");
    png[16..20].copy_from_slice(&64u32.to_be_bytes());
    png[20..24].copy_from_slice(&64u32.to_be_bytes());
    std::fs::write(
        narrow.join("launcher").join("art").join("home-banner.png"),
        png,
    )
    .unwrap();
    std::fs::write(narrow.join("BLauncher.exe"), b"exe").unwrap();
    assert!(super::local_hero::resolve_local_own_hero(
        &dir,
        "stemnarrow",
        &narrow.join("BLauncher.exe"),
        500
    )
    .is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn store_parser_and_ladder_agree_on_fixture_data() {
    let store = parse_store_media(&store_json());
    let ladder = steam_wide_ladder("900001", &store);
    assert!(ladder[0].1.ends_with("/library_hero.jpg"));
    assert!(ladder.iter().any(|(_, u)| u.ends_with("page_bg_raw.jpg")));
    assert!(ladder.last().unwrap().1.ends_with("/header.jpg"));
}
