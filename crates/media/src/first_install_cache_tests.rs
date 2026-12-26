//! Regression tests (no network) for 429 Retry-After queuing, transient
//! caching refusal, and one-time matcher-version cache migration.

use super::{ok_json, status, FakeHttp};
use crate::cache::{load_media_cache, save_media_cache, MediaPaths, CURRENT_MATCHER_VERSION};
use crate::migration::migrate_matcher_caches_once;
use crate::models::{MediaCredentials, MediaResult};
use crate::resolver::MediaResolver;
use crate::sources::endpoints::ProviderEndpoints;
use crate::steam_queue::SteamRequestQueue;
use crate::time::{format_iso_utc_ms, Clock, FakeClock};
use std::collections::HashMap;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("radial-first-install-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn rate_limited_steam_request_honors_retry_after_and_retries_after_cooldown() {
    let clock = FakeClock::new(10_000_000);
    let queue = SteamRequestQueue::new();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls_c = std::sync::Arc::clone(&calls);
    let http = FakeHttp::new(move |_| {
        let n = calls_c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if n == 0 {
            status(429, Some(30))
        } else {
            ok_json(r#"{"ok":true}"#)
        }
    });
    let first = queue.get("http://mock/a", &http, &clock, &|_| {}).unwrap();
    assert_eq!(first.status, 429);
    clock.advance_ms(10_000);
    let blocked = queue.get("http://mock/b", &http, &clock, &|_| {}).unwrap();
    assert_eq!(blocked.status, 429);
    assert_eq!(http.seen().len(), 1);
    clock.advance_ms(25_000);
    let retried = queue.get("http://mock/c", &http, &clock, &|_| {}).unwrap();
    assert_eq!(retried.status, 200);
    assert_eq!(http.seen().len(), 2);
}

#[test]
fn transient_failure_prevents_final_30_day_caching() {
    let dir = temp_dir("transient-cache");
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
        MediaPaths::from_dir(dir.clone()),
        MediaCredentials::default(),
        &clock,
        &http,
        &|_| {},
    )
    .with_endpoints(ProviderEndpoints::for_mock_base("http://mock"))
    .with_steam_queue(SteamRequestQueue::new());
    let _ = resolver.resolve("FS_example", "Example Game", None);
    assert!(
        load_media_cache(&MediaPaths::from_dir(dir.clone()).cache_file, &clock).is_empty(),
        "transient 429 must not freeze result in 30-day cache"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn matcher_migration_runs_once_and_preserves_manual_and_overrides() {
    let dir = temp_dir("migration");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let now_iso = format_iso_utc_ms(clock.now_unix_ms());
    let mut cache = HashMap::new();
    cache.insert(
        "FS_mouth washing".to_owned(),
        MediaResult {
            title: "Mouth".to_owned(),
            cached_at: now_iso.clone(),
            lookup_version: 7,
            ..Default::default()
        },
    );
    cache.insert(
        "Manual_custom".to_owned(),
        MediaResult {
            title: "Custom Game".to_owned(),
            cached_at: now_iso.clone(),
            lookup_version: 7,
            ..Default::default()
        },
    );
    cache.insert(
        "FS_overridden".to_owned(),
        MediaResult {
            title: "Chosen Match".to_owned(),
            cached_at: now_iso,
            lookup_version: 7,
            ..Default::default()
        },
    );
    save_media_cache(&paths.cache_file, &cache).unwrap();
    std::fs::write(
        &paths.overrides_file,
        r#"{"FS_overridden":{"AppId":"49520","DisplayName":"Chosen Match"}}"#,
    )
    .unwrap();
    std::fs::write(
        &paths.resolved_ids_file,
        r#"{"FS_mouth washing":{"IgdbGameId":"111"},"FS_overridden":{"IgdbGameId":"222"}}"#,
    )
    .unwrap();

    let first = migrate_matcher_caches_once(&paths);
    assert!(first.ran);
    // Non-destructive migration drops only the wrong one-word match ("Mouth"
    // for "Mouth washing") and preserves manual + override entries.
    assert_eq!(first.dropped_media_cache, 1);
    let reloaded: HashMap<String, MediaResult> =
        serde_json::from_str(&std::fs::read_to_string(&paths.cache_file).unwrap()).unwrap();
    assert!(!reloaded.contains_key("FS_mouth washing"));
    assert!(reloaded.contains_key("Manual_custom"));
    assert!(reloaded.contains_key("FS_overridden"));

    let second = migrate_matcher_caches_once(&paths);
    assert!(!second.ran);
    assert!(crate::migration::read_matcher_version(&dir) >= crate::migration::MIGRATION_VERSION);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migration_version_9_repairs_profiles_already_stamped_8_by_broken_build() {
    use crate::failure_cache::{MediaFailureCache, MediaFailureKind};
    let dir = temp_dir("mig-v8-stamped");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    std::fs::write(dir.join("matcher_state.json"), r#"{"matcherVersion":8}"#).unwrap();
    let mut fails = MediaFailureCache::default();
    fails.record("Steam_5208630", "Steam", MediaFailureKind::NotFound, &clock);
    fails.save(&paths.failure_cache_file).unwrap();
    let mut cache = HashMap::new();
    let entry = MediaResult {
        title: "Fart Together Demo".to_owned(),
        poster_url: "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/5208630/h/header.jpg".into(),
        cached_at: format_iso_utc_ms(clock.now_unix_ms()),
        lookup_version: CURRENT_MATCHER_VERSION,
        ..Default::default()
    };
    cache.insert("Steam_5208630".to_owned(), entry);
    save_media_cache(&paths.cache_file, &cache).unwrap();

    let report = migrate_matcher_caches_once(&paths);
    assert!(report.ran, "v8-stamped profile must run repair migration");
    assert_eq!(report.dropped_media_cache, 0);
    let fails_after = MediaFailureCache::load(&paths.failure_cache_file);
    assert!(
        fails_after
            .is_blocked("Steam_5208630", "Steam", &clock)
            .is_none(),
        "stale NotFound block cleared"
    );
    assert!(load_media_cache(&paths.cache_file, &clock).contains_key("Steam_5208630"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn partial_rescan_after_429_keeps_old_cache_and_preserves_video_in_memory() {
    let dir = temp_dir("rescan-partial-429");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let now_iso = format_iso_utc_ms(clock.now_unix_ms());
    let mut cache = HashMap::new();
    let entry = MediaResult {
        title: "Example Game".to_owned(),
        source: "Steam".to_owned(),
        genre: "Action".to_owned(),
        description: "Old full description".to_owned(),
        poster_url: "https://cdn.akamai.steamstatic.com/steam/apps/1/header.jpg".to_owned(),
        video_url: "https://video.akamai.steamstatic.com/1/prev.mp4".to_owned(),
        video_type: "mp4".to_owned(),
        video_source: "Steam".to_owned(),
        cached_at: now_iso,
        lookup_version: CURRENT_MATCHER_VERSION,
        ..Default::default()
    };
    cache.insert("FS_example".to_owned(), entry);
    save_media_cache(&paths.cache_file, &cache).unwrap();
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
    resolver.on_rescan_game("FS_example", "FS_example");
    let res = resolver.resolve("FS_example", "Example Game", None);
    assert!(res.retryable, "partial 429 rescan is never final");
    assert_eq!(
        res.video_url, "https://video.akamai.steamstatic.com/1/prev.mp4",
        "previous video kept"
    );
    assert!(!res.description.is_empty(), "description kept");
    let disk = load_media_cache(&paths.cache_file, &clock);
    assert_eq!(
        disk["FS_example"].video_url,
        "https://video.akamai.steamstatic.com/1/prev.mp4"
    );
    assert!(
        !disk["FS_example"].retryable,
        "on-disk good entry untouched by failed rescan"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn steam_hls_mp4_and_youtube_videos_survive_full_resolve_and_cache() {
    use crate::sources::steam::resolve_steam_queued;
    use crate::sources::SourceOutcome;
    use radial_core::naming::NameCandidateGenerator;
    let hls_http = FakeHttp::new(|url| {
        if url.contains("appids=5208630") {
            ok_json(
                r#"{"5208630":{"success":true,"data":{"name":"Fart Together Demo","header_image":"https://cdn.akamai.steamstatic.com/steam/apps/5208630/header.jpg","movies":[{"hls_h264":"https://video.akamai.steamstatic.com/h/hls_264_master.m3u8","mp4":{"max":"https://video.akamai.steamstatic.com/h/max.mp4"}}]}}}"#,
            )
        } else {
            ok_json(r#"{"response":{"store_items":[]}}"#)
        }
    });
    let ep = ProviderEndpoints::for_mock_base("http://mock");
    let cands = NameCandidateGenerator::generate(Some("Fart Together Demo"), 6);
    let clock = FakeClock::new(1_700_000_000_000);
    let SourceOutcome::Found(mut hls) = resolve_steam_queued(
        "Fart Together Demo",
        Some("5208630"),
        &cands,
        &hls_http,
        &ep,
        &SteamRequestQueue::new(),
        &clock,
        &|_| {},
    ) else {
        panic!("expected Steam HLS Found");
    };
    assert!(
        hls.video_url.ends_with(".m3u8") && hls.video_type == "hls" && hls.video_source == "Steam"
    );
    hls.cached_at = format_iso_utc_ms(clock.now_unix_ms());

    let dir = temp_dir("videos-roundtrip");
    let paths = MediaPaths::from_dir(dir.clone());
    let mut cache = HashMap::new();
    cache.insert("Steam_hls".to_owned(), hls);
    let yt = MediaResult {
        title: "YT Game".to_owned(),
        video_type: "youtube".to_owned(),
        video_source: "IGDB".to_owned(),
        video_ids: vec!["dQw4w9WgXcQ".to_owned(), "2UJxaWZoK6Y".to_owned()],
        cached_at: format_iso_utc_ms(clock.now_unix_ms()),
        ..Default::default()
    };
    cache.insert("FS_yt".to_owned(), yt);
    save_media_cache(&paths.cache_file, &cache).unwrap();
    let loaded = load_media_cache(&paths.cache_file, &clock);
    assert_eq!(
        loaded["Steam_hls"].video_url,
        "https://video.akamai.steamstatic.com/h/hls_264_master.m3u8"
    );
    assert_eq!(loaded["FS_yt"].video_ids.len(), 2);
    assert_eq!(loaded["FS_yt"].video_type, "youtube");
    assert_eq!(loaded["FS_yt"].video_source, "IGDB");
    let _ = std::fs::remove_dir_all(&dir);
}
