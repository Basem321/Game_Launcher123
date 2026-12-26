//! Client mock-transport tests: IGDB first, fallback to Steam, per-field
//! best-image selection across three sources, low-resolution handling and
//! permanent IGDB id storage.

use radial_media::models::MediaResult;
use radial_media::online::OnlineMediaConfig;
use radial_media::time::FakeClock;

mod support;
use support::online::*;

fn worker_game_routes(url: &str) -> MockReply {
    if url.contains("media.example/v1/match") {
        return ok(match_body(&[("42", "Portal 2", 1.0)]));
    }
    if url.contains("media.example/v1/game/42") {
        return ok(game_body(
            "42",
            "Portal 2",
            "IGDB summary",
            Some("co1"),
            &[("art1", 1920, 1080)],
        ));
    }
    if url.contains("media.example/v1/sgdb/match") {
        return ok(sgdb_match_body("55", "Portal 2"));
    }
    if url.contains("media.example/v1/sgdb/art/55") {
        return ok(sgdb_art_body(
            "55",
            &[("https://cdn2.steamgriddb.com/hero/h1.png", 1920, 1080, 8.0)],
            &[("https://cdn2.steamgriddb.com/grid/g1.png", 1024, 1536, 7.0)],
            &["https://cdn2.steamgriddb.com/logo/l1.png"],
        ));
    }
    if url.contains("store.steampowered.com/api/storesearch") {
        return ok(steam_store_body(&[("620", "Portal 2")]));
    }
    if url.contains("store.steampowered.com/api/appdetails") {
        return ok(steam_app_body("620", "Portal 2", "Steam summary"));
    }
    not_found()
}

#[test]
fn igdb_first_merges_metadata_per_field_art_and_reuses_stored_ids() {
    let dir = online_dir("igdb-first");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(worker_game_routes);
    let sleep_fn = no_sleep(&clock);
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let media = resolver.resolve("uid_portal2", "Portal 2", Some("620"));

    assert_eq!(media.source, "IGDB");
    assert_eq!(media.title, "Portal 2");
    assert_eq!(media.description, "IGDB summary", "metadata prefers IGDB");
    assert_eq!(media.genre, "Action, Adventure");
    assert_eq!(media.igdb_game_id, "42");
    assert_eq!(media.igdb_url, "https://www.igdb.com/games/42");
    assert_eq!(media.steam_grid_db_game_id, "55");
    assert_eq!(media.app_id, "620", "Steam AppID kept for launch/video");
    assert!(media.video_url.ends_with("/movie.mp4"), "Steam video kept");

    // Per-field best artwork: SGDB grid 1024x1536 beats IGDB 528x748 portrait;
    // IGDB 1920x1080 artwork wins the wide tie over SGDB 1920x1080 by source.
    assert_eq!(media.cover_url, "https://cdn2.steamgriddb.com/grid/g1.png");
    assert_eq!(
        media.hero_url,
        "https://images.igdb.com/igdb/image/upload/t_1080p/art1.jpg"
    );
    assert_eq!(media.logo_url, "https://cdn2.steamgriddb.com/logo/l1.png");
    let sources: Vec<&str> = media
        .background_candidates
        .iter()
        .map(|c| c.source.as_str())
        .collect();
    assert!(
        sources.contains(&"IGDB") && sources.contains(&"SteamGridDB") && sources.contains(&"Steam")
    );
    assert!(media.portrait_candidates.len() >= 2);
    assert!(media.has_image() && media.has_video());

    // Worker requests carried the install id and no provider credentials.
    let headers = transport
        .headers_for("media.example/v1/match")
        .expect("match request recorded");
    assert!(headers
        .iter()
        .any(|(k, v)| k == "X-Radial-Install-Id" && v == "install-test-1234"));
    for (name, _) in &headers {
        let lower = name.to_ascii_lowercase();
        assert!(!matches!(lower.as_str(), "authorization" | "client-id"));
    }

    // Stored ids persist permanently and are re-verified before art fetch:
    // IGDB stored id uses /v1/game/{id} title gate; SGDB art has no title so
    // non-manual stored ids re-verify via /v1/sgdb/match title search first.
    let paths = radial_media::cache::MediaPaths::from_dir(dir.clone());
    std::fs::remove_file(&paths.cache_file).unwrap();
    let ids_raw = std::fs::read_to_string(&paths.resolved_ids_file).unwrap();
    assert!(ids_raw.contains("42") && ids_raw.contains("55"));
    let before_match = transport.count("/v1/match");
    let before_sgdb_match = transport.count("/v1/sgdb/match");
    let before_game = transport.count("/v1/game/42");
    let mut second = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let again = second.resolve("uid_portal2", "Portal 2", Some("620"));
    assert_eq!(again.igdb_game_id, "42");
    assert_eq!(
        transport.count("/v1/match"),
        before_match,
        "no second IGDB search"
    );
    assert_eq!(
        transport.count("/v1/sgdb/match"),
        before_sgdb_match + 1,
        "SGDB stored id re-verified by title match before art fetch"
    );
    assert!(transport.count("/v1/sgdb/art/55") >= 2);
    assert_eq!(transport.count("/v1/game/42"), before_game + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn igdb_no_match_falls_back_to_steam_and_uses_steam_portrait_and_wide_art() {
    let dir = online_dir("no-match");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example") {
            return not_found();
        }
        if url.contains("store.steampowered.com/api/storesearch") {
            return ok(steam_store_body(&[("777", "Fallback Game")]));
        }
        if url.contains("store.steampowered.com/api/appdetails") {
            return ok(steam_app_body("777", "Fallback Game", "Steam desc"));
        }
        not_found()
    });
    let sleep_fn = no_sleep(&clock);
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let media = resolver.resolve("uid_fallback", "Fallback Game", None);
    assert_eq!(media.source, "Steam");
    assert_eq!(media.app_id, "777");
    assert_eq!(media.title, "Fallback Game");
    assert_eq!(media.description, "Steam desc");
    assert!(media
        .cover_url
        .ends_with("/steam/apps/777/library_600x900.jpg"));
    assert!(media.hero_url.ends_with("/steam/apps/777/library_hero.jpg"));
    assert!(media.has_image());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn igdb_without_art_keeps_igdb_metadata_and_fills_art_from_steam() {
    let dir = online_dir("igdb-no-art");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example/v1/match") {
            return ok(match_body(&[("9", "Artless Game", 0.98)]));
        }
        if url.contains("media.example/v1/game/9") {
            return ok(game_body("9", "Artless Game", "IGDB text", None, &[]));
        }
        if url.contains("media.example") {
            return not_found();
        }
        if url.contains("store.steampowered.com/api/storesearch") {
            return ok(steam_store_body(&[("888", "Artless Game")]));
        }
        if url.contains("store.steampowered.com/api/appdetails") {
            return ok(steam_app_body("888", "Artless Game", "Steam text"));
        }
        not_found()
    });
    let sleep_fn = no_sleep(&clock);
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let media = resolver.resolve("uid_artless", "Artless Game", None);
    assert_eq!(media.source, "IGDB");
    assert_eq!(media.description, "IGDB text");
    assert_eq!(media.igdb_game_id, "9");
    assert!(media
        .cover_url
        .ends_with("/steam/apps/888/library_600x900.jpg"));
    assert!(media.hero_url.ends_with("/steam/apps/888/library_hero.jpg"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn low_resolution_or_missing_wide_art_is_never_chosen_as_hero_backdrop() {
    let dir = online_dir("low-res");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example/v1/match") {
            return ok(match_body(&[("5", "Cover Only", 1.0)]));
        }
        if url.contains("media.example/v1/game/5") {
            return ok(game_body(
                "5",
                "Cover Only",
                "Only a cover",
                Some("co5"),
                &[],
            ));
        }
        if url.contains("media.example") {
            return not_found();
        }
        not_found()
    });
    let sleep_fn = no_sleep(&clock);
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let media = resolver.resolve("uid_coveronly", "Cover Only", None);
    assert!(media.cover_url.contains("/t_cover_big_2x/co5.jpg"));
    assert!(
        media.hero_url.is_empty(),
        "no wide candidate may become the hero backdrop: {}",
        media.hero_url
    );
    assert!(!media.hero_url.contains("header.jpg"));
    assert_eq!(
        media.poster_url, media.cover_url,
        "cover stays the fallback image"
    );
    assert!(media.background_candidates.is_empty());
    assert!(media.has_image());

    // Direct source-level check: a 460x215 header candidate is filtered out.
    let mut probe = MediaResult {
        background_candidates: vec![radial_media::models::GameMediaImageCandidate {
            url: "https://cdn.akamai.steamstatic.com/steam/apps/111/header.jpg".into(),
            source: "Steam".into(),
            is_panoramic_fallback: false,
            width: 460,
            height: 215,
            score: 10.0,
        }],
        ..Default::default()
    };
    radial_media::artwork_select::select_best_artwork(&mut probe);
    assert!(probe.hero_url.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn empty_worker_url_and_privacy_toggle_off_make_no_worker_calls() {
    for (tag, config) in [
        (
            "empty-url",
            OnlineMediaConfig {
                enabled: true,
                worker_url: String::new(),
                install_id: "install-test-1234".into(),
            },
        ),
        (
            "toggle-off",
            OnlineMediaConfig {
                enabled: false,
                worker_url: "https://media.example".into(),
                install_id: "install-test-1234".into(),
            },
        ),
    ] {
        let dir = online_dir(tag);
        let clock = FakeClock::new(1_700_000_000_000);
        let transport = RouteMock::new(|url| {
            if url.contains("store.steampowered.com/api/storesearch") {
                return ok(steam_store_body(&[("321", "Keyless Game")]));
            }
            if url.contains("store.steampowered.com/api/appdetails") {
                return ok(steam_app_body("321", "Keyless Game", "Keyless desc"));
            }
            not_found()
        });
        let sleep_fn = no_sleep(&clock);
        let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, config);
        let media = resolver.resolve("uid_keyless", "Keyless Game", None);
        assert_eq!(media.source, "Steam", "{tag}");
        assert_eq!(media.app_id, "321", "{tag}");
        assert_eq!(transport.count("media.example"), 0, "{tag}: no Worker call");
        let log = std::fs::read_to_string(
            radial_media::cache::MediaPaths::from_dir(dir.clone()).log_file,
        )
        .unwrap();
        assert!(
            log.contains("skipped: online media service disabled"),
            "{tag}: silent skip logged"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
