//! No-network regression tests for non-destructive migration, partial 429
//! handling, `success=15` browse fallback, and HLS/mp4/YouTube video survival.

use super::{ok_json, status, FakeHttp};
use crate::cache::{load_media_cache, save_media_cache, MediaPaths, CURRENT_MATCHER_VERSION};
use crate::migration::migrate_matcher_caches_once;
use crate::models::{MediaCredentials, MediaResult};
use crate::resolver::MediaResolver;
use crate::sources::endpoints::ProviderEndpoints;
use crate::sources::steam::resolve_steam_queued;
use crate::sources::SourceOutcome;
use crate::steam_queue::SteamRequestQueue;
use crate::time::{format_iso_utc_ms, Clock, FakeClock};
use radial_core::naming::NameCandidateGenerator;
use std::collections::HashMap;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("radial-media-reg-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn migration_with_all_providers_failing_keeps_art_description_and_video() {
    let dir = temp_dir("mig-keep");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let now_iso = format_iso_utc_ms(clock.now_unix_ms());
    let mut cache = HashMap::new();
    cache.insert(
        "Steam_5208630".to_owned(),
        MediaResult {
            title: "Fart Together Demo".to_owned(),
            app_id: "5208630".to_owned(),
            source: "Steam".to_owned(),
            genre: "Comedy".to_owned(),
            description: "Saved demo description".to_owned(),
            hero_url: "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5208630/h/header.jpg".to_owned(),
            poster_url: "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5208630/h/header.jpg".to_owned(),
            video_url: "https://video.akamai.steamstatic.com/store_trailers/5208630/t/hls_264_master.m3u8".to_owned(),
            video_type: "hls".to_owned(),
            video_source: "Steam".to_owned(),
            cached_at: now_iso,
            lookup_version: 7,
            ..Default::default()
        },
    );
    save_media_cache(&paths.cache_file, &cache).unwrap();

    let report = migrate_matcher_caches_once(&paths);
    assert!(report.ran);
    assert_eq!(report.dropped_media_cache, 0, "plausible entry kept");

    // Re-resolve when every provider returns 404/failure.
    let http = FakeHttp::new(|_| status(404, None));
    let mut resolver = MediaResolver::load(
        paths.clone(),
        MediaCredentials::default(),
        &clock,
        &http,
        &|_| {},
    )
    .with_endpoints(ProviderEndpoints::for_mock_base("http://mock"))
    .with_steam_queue(SteamRequestQueue::new());
    let res = resolver.resolve("Steam_5208630", "Fart Together Demo", Some("5208630"));
    assert_eq!(res.source, "Steam");
    assert_eq!(res.description, "Saved demo description");
    assert_eq!(res.genre, "Comedy");
    assert!(res.hero_url.contains("/5208630/h/header.jpg"));
    assert!(res.video_url.ends_with(".m3u8"));
    assert_eq!(res.video_source, "Steam");
    assert!(
        res.retryable,
        "failed all-provider re-resolve stays retryable"
    );
    assert!(
        load_media_cache(&paths.cache_file, &clock).is_empty(),
        "failed re-resolve must not overwrite preserved cache as final lv8"
    );
    let raw = crate::cache::load_media_cache_raw(&paths.cache_file);
    assert_eq!(raw["Steam_5208630"].description, "Saved demo description");
    assert!(raw["Steam_5208630"]
        .hero_url
        .contains("/5208630/h/header.jpg"));
    assert!(raw["Steam_5208630"].video_url.ends_with(".m3u8"));
    assert_eq!(
        raw["Steam_5208630"].lookup_version, 7,
        "old disk entry left untouched"
    );
    // Explicit Rescan must also keep art, description and video on all-provider failure.
    resolver.on_rescan_game("Steam_5208630", "Steam_5208630");
    let rescan = resolver.resolve("Steam_5208630", "Fart Together Demo", Some("5208630"));
    assert_eq!(rescan.description, "Saved demo description");
    assert!(rescan.retryable && rescan.video_url.ends_with(".m3u8"));
    assert_eq!(
        crate::cache::load_media_cache_raw(&paths.cache_file)["Steam_5208630"].description,
        "Saved demo description",
        "rescan never wipes old disk entry"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn partial_result_after_429_is_retryable_and_not_final() {
    let dir = temp_dir("partial-429");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let http = FakeHttp::new(|url| {
        if url.contains("/steam/") {
            status(429, Some(60))
        } else if url.contains("/wiki/") {
            ok_json(
                r#"{"type":"standard","title":"Example Game","description":"2024 video game","extract":"Example Game is a video game.","originalimage":{"source":"https://upload.wikimedia.org/ok.jpg"}}"#,
            )
        } else {
            status(404, None)
        }
    });
    let mut resolver = MediaResolver::load(
        paths.clone(),
        MediaCredentials::default(),
        &clock,
        &http,
        &|_| {},
    )
    .with_endpoints(ProviderEndpoints::for_mock_base("http://mock"))
    .with_steam_queue(SteamRequestQueue::new());
    let partial = resolver.resolve("FS_example", "Example Game", None);
    assert!(partial.has_image());
    assert!(!partial.has_video());
    assert!(
        partial.retryable,
        "partial result after 429 must be retryable"
    );
    assert!(load_media_cache(&paths.cache_file, &clock).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn browse_success_15_still_reaches_header_fallback_and_keeps_video() {
    let http = FakeHttp::new(|url| {
        if url.contains("appids=5208630") {
            ok_json(
                r#"{"5208630":{"success":true,"data":{"name":"Sample Demo","header_image":"https://cdn.akamai.steamstatic.com/steam/apps/5208630/header.jpg","movies":[{"mp4":{"480":"https://video.akamai.steamstatic.com/store_trailers/5208630/trailer_480.mp4"}}]}}}"#,
            )
        } else if url.contains("IStoreBrowseService/GetItems") {
            ok_json(r#"{"response":{"store_items":[{"appid":5208630,"success":15}]}}"#)
        } else {
            status(404, None)
        }
    });
    let ep = ProviderEndpoints::for_mock_base("http://mock");
    let cands = NameCandidateGenerator::generate(Some("Sample Demo"), 6);
    let out = resolve_steam_queued(
        "Sample Demo",
        Some("5208630"),
        &cands,
        &http,
        &ep,
        &SteamRequestQueue::new(),
        &FakeClock::new(1_700_000_000_000),
        &|_| {},
    );
    let SourceOutcome::Found(media) = out else {
        panic!("success=15 must not abort appdetails/header fallback");
    };
    assert!(media.hero_url.ends_with("/header.jpg"));
    assert!(media.video_url.ends_with("trailer_480.mp4"));
    assert_eq!(media.video_type, "mp4");
    assert_eq!(media.video_source, "Steam");
}

#[test]
fn blocked_transient_provider_stays_retryable_then_recovers_after_rescan() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let dir = temp_dir("blocked-transient");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let ok = Arc::new(AtomicBool::new(false));
    let ok_handler = Arc::clone(&ok);
    let http = FakeHttp::new(move |url| {
        if url.contains("IStoreBrowseService/GetItems") {
            ok_json(r#"{"response":{"store_items":[]}}"#)
        } else if url.starts_with("http://mock/steam/") {
            if ok_handler.load(Ordering::SeqCst) {
                ok_json(
                    r#"{"5208630":{"success":true,"data":{"name":"Sample Demo","header_image":"https://cdn.akamai.steamstatic.com/steam/apps/5208630/header.jpg","movies":[{"mp4":{"480":"https://video.akamai.steamstatic.com/store_trailers/5208630/trailer_480.mp4"}}]}}}"#,
                )
            } else {
                status(429, Some(60))
            }
        } else if url.contains("/wiki/") {
            ok_json(
                r#"{"type":"standard","title":"Example Game","description":"2024 video game","extract":"Example Game is a video game.","originalimage":{"source":"https://upload.wikimedia.org/ok.jpg"}}"#,
            )
        } else {
            status(404, None)
        }
    });
    let mut resolver = MediaResolver::load(
        paths.clone(),
        MediaCredentials::default(),
        &clock,
        &http,
        &|_| {},
    )
    .with_endpoints(ProviderEndpoints::for_mock_base("http://mock"))
    .with_steam_queue(SteamRequestQueue::new());
    let first = resolver.resolve("FS_example", "Example Game", None);
    assert!(first.has_image() && !first.has_video() && first.retryable);
    let steam_calls = |http: &FakeHttp| {
        http.seen()
            .iter()
            .filter(|u| u.starts_with("http://mock/steam/"))
            .count()
    };
    let before = steam_calls(&http);
    let second = resolver.resolve("FS_example", "Example Game", None);
    assert_eq!(
        steam_calls(&http),
        before,
        "blocked Steam must be skipped on the next attempt"
    );
    assert!(
        second.retryable,
        "a skipped blocked transient provider keeps the result incomplete"
    );
    assert!(load_media_cache(&paths.cache_file, &clock).is_empty());
    clock.advance_ms(61_000);
    resolver.on_rescan_game("FS_example", "FS_example");
    ok.store(true, Ordering::SeqCst);
    let recovered = resolver.resolve("FS_example", "Example Game", Some("5208630"));
    assert!(!recovered.retryable, "recovered result is final");
    assert!(recovered.video_url.ends_with("trailer_480.mp4"));
    assert_eq!(recovered.video_type, "mp4");
    assert_eq!(recovered.video_source, "Steam");
    let loaded = load_media_cache(&paths.cache_file, &clock);
    assert!(loaded["FS_example"].video_url.ends_with("trailer_480.mp4"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn steam_hls_mp4_and_youtube_videos_survive_merge_and_cache() {
    let dir = temp_dir("video-survive");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let now_iso = format_iso_utc_ms(clock.now_unix_ms());
    let mut cache = HashMap::new();
    cache.insert(
        "Steam_1".to_owned(),
        MediaResult {
            title: "HLS Game".to_owned(),
            video_url: "https://video.akamai.steamstatic.com/1/hls_264_master.m3u8".to_owned(),
            video_type: "hls".to_owned(),
            video_source: "Steam".to_owned(),
            cached_at: now_iso.clone(),
            lookup_version: CURRENT_MATCHER_VERSION,
            ..Default::default()
        },
    );
    cache.insert(
        "Steam_2".to_owned(),
        MediaResult {
            title: "MP4 Game".to_owned(),
            video_url: "https://video.akamai.steamstatic.com/2/movie.mp4".to_owned(),
            video_type: "mp4".to_owned(),
            video_source: "Steam".to_owned(),
            cached_at: now_iso.clone(),
            lookup_version: CURRENT_MATCHER_VERSION,
            ..Default::default()
        },
    );
    cache.insert(
        "FS_yt".to_owned(),
        MediaResult {
            title: "YT Game".to_owned(),
            video_type: "youtube".to_owned(),
            video_source: "IGDB".to_owned(),
            video_ids: vec!["dQw4w9WgXcQ".to_owned()],
            cached_at: now_iso,
            lookup_version: CURRENT_MATCHER_VERSION,
            ..Default::default()
        },
    );
    save_media_cache(&paths.cache_file, &cache).unwrap();
    let loaded = load_media_cache(&paths.cache_file, &clock);
    assert_eq!(loaded["Steam_1"].video_type, "hls");
    assert_eq!(loaded["Steam_2"].video_type, "mp4");
    assert_eq!(loaded["FS_yt"].video_ids, vec!["dQw4w9WgXcQ"]);
    assert_eq!(loaded["FS_yt"].video_type, "youtube");
    let _ = std::fs::remove_dir_all(&dir);
}
