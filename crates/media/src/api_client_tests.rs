use super::api_client_support::{cands, spawn_mock_http, MockReply, TestUreqTransport};
use crate::cache::MediaPaths;
use crate::failure_cache::MediaFailureKind;
use crate::models::{MediaCredentials, UreqTransport};
use crate::resolver::MediaResolver;
use crate::sources::endpoints::ProviderEndpoints;
use crate::sources::igdb::{resolve_igdb_with_endpoints, IgdbClientState};
use crate::sources::proxy::resolve_proxy;
use crate::sources::sgdb::resolve_sgdb_with_endpoints;
use crate::sources::steam::resolve_steam_with_endpoints;
use crate::sources::wikipedia::resolve_wikipedia_with_endpoints;
use crate::sources::SourceOutcome;
use crate::time::FakeClock;
use std::time::Duration;

#[test]
fn real_ureq_clients_handle_200_redirects_mp4_fallback_and_header_isolation() {
    let (base, captured) = spawn_mock_http(|path, _| {
        if path.starts_with("/steam/api/storesearch/") {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"items":[{"id":0,"name":"Zero"},{"id":"0480","name":"Spacewar"},{"id":1234,"name":"Mock Quest"},{"id":1234,"name":"Mock Quest"}]}"#.into(),
                vec![],
            )
        } else if path.starts_with("/steam/api/appdetails") {
            MockReply::Raw(
                302,
                "text/plain",
                String::new(),
                vec![("Location", "/steam/appdetails-real")],
            )
        } else if path == "/steam/appdetails-real" {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"1234":{"success":true,"data":{"name":"Mock Quest","short_description":"Desc","genres":[{"description":"RPG"}],"header_image":"https://cdn.akamai.steamstatic.com/1234/header.jpg","movies":[{"hls_h264":"","mp4":{"max":"https://cdn.akamai.steamstatic.com/1234/movie.mp4"}}]}}}"#.into(),
                vec![],
            )
        } else if path == "/oauth2/token" {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"access_token":"tok","expires_in":3600}"#.into(),
                vec![],
            )
        } else if path == "/igdb/v4/games" {
            MockReply::Raw(
                200,
                "application/json",
                r#"[{"id":9,"name":"Mock Quest","cover":{"image_id":"../evil"},"artworks":[{"image_id":"art_1"}],"videos":[{"video_id":""},{"video_id":"dQw4w9WgXcQ"}]}]"#.into(),
                vec![],
            )
        } else if path.starts_with("/sgdb/api/v2/search/autocomplete/") {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"data":[{"id":77,"name":"Mock Quest"}]}"#.into(),
                vec![],
            )
        } else if path == "/sgdb/api/v2/heroes/game/77" {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"data":[{"url":"","width":1920,"height":1080,"score":9.0},{"url":"https://cdn.steamgriddb.com/hero/ok.png","width":1920,"height":1080,"score":5.0}]}"#.into(),
                vec![],
            )
        } else if path.starts_with("/wiki/api/rest_v1/page/summary/") {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"title":"Mock Quest","extract":"Summary","originalimage":{"source":"https://upload.wikimedia.org/mock.jpg"}}"#.into(),
                vec![],
            )
        } else {
            MockReply::Raw(404, "application/json", "{}".into(), vec![])
        }
    });

    let endpoints = ProviderEndpoints::for_mock_base(&base);
    let transport = UreqTransport;
    let steam = resolve_steam_with_endpoints(
        "Mock Quest",
        None,
        &cands("Mock Quest"),
        &transport,
        &endpoints,
    );
    match steam {
        SourceOutcome::Found(m) => {
            assert_eq!(m.app_id, "1234");
            assert_eq!(m.video_type, "mp4");
            assert!(m.video_url.ends_with("/movie.mp4"));
        }
        other => panic!("expected steam Found, got {other:?}"),
    }

    let mut igdb_state = IgdbClientState::default();
    let clock = FakeClock::new(1_700_000_000_000);
    let creds = MediaCredentials {
        igdb_client_id: "test-id".into(),
        igdb_client_secret: "test-sec".into(),
        steam_grid_db_api_key: "test-sgdb".into(),
        ..Default::default()
    };
    let igdb = resolve_igdb_with_endpoints(
        "Mock Quest",
        None,
        &cands("Mock Quest"),
        &creds,
        &mut igdb_state,
        &clock,
        &|_| {},
        &transport,
        &endpoints,
    );
    match igdb {
        SourceOutcome::Found(m) => {
            assert!(m.cover_url.is_empty(), "malformed cover image_id rejected");
            assert_eq!(m.video_ids, vec!["dQw4w9WgXcQ"]);
            assert!(m
                .hero_url
                .contains("/igdbimg/igdb/image/upload/t_1080p/art_1.jpg"));
        }
        other => panic!("expected igdb Found, got {other:?}"),
    }

    let sgdb = resolve_sgdb_with_endpoints(
        "Mock Quest",
        None,
        "test-sgdb",
        &cands("Mock Quest"),
        &transport,
        &endpoints,
    );
    assert!(matches!(sgdb, SourceOutcome::Found(m) if m.hero_url.ends_with("/ok.png")));

    let wiki = resolve_wikipedia_with_endpoints(
        "Mock Quest",
        &cands("Mock Quest"),
        &transport,
        &endpoints,
    );
    assert!(matches!(wiki, SourceOutcome::Found(m) if m.source == "Wikipedia"));

    // Verify Steam & Wikipedia requests never leaked credentials.
    let reqs = captured.lock().unwrap();
    for req in reqs
        .iter()
        .filter(|r| r.path.starts_with("/steam/") || r.path.starts_with("/wiki/"))
    {
        assert!(!req
            .headers
            .iter()
            .any(|(k, _)| k == "authorization" || k == "client-id" || k == "x-radial-token"));
    }
}

#[test]
fn real_ureq_clients_handle_http_errors_malformed_json_empty_and_unexpected_types() {
    let (base, _) = spawn_mock_http(|path, _| {
        if path.contains("err400") {
            MockReply::Raw(400, "application/json", "{}".into(), vec![])
        } else if path.contains("err401") {
            MockReply::Raw(401, "application/json", "{}".into(), vec![])
        } else if path.contains("err403") {
            MockReply::Raw(403, "application/json", "{}".into(), vec![])
        } else if path.contains("err404") {
            MockReply::Raw(404, "application/json", "{}".into(), vec![])
        } else if path.contains("err429") {
            MockReply::Raw(
                429,
                "application/json",
                "{}".into(),
                vec![("Retry-After", "0")],
            )
        } else if path.contains("err500") {
            MockReply::Raw(500, "application/json", "{}".into(), vec![])
        } else if path.contains("badjson") {
            MockReply::Raw(200, "application/json", "{bad".into(), vec![])
        } else if path.contains("emptyobj") {
            MockReply::Raw(200, "application/json", "{}".into(), vec![])
        } else if path.contains("badtypes") {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"Title":123,"items":"bad","data":99}"#.into(),
                vec![],
            )
        } else {
            MockReply::Raw(
                200,
                "application/json",
                r#"{"items":[],"data":[]}"#.into(),
                vec![],
            )
        }
    });
    let ep = ProviderEndpoints::for_mock_base(&base);
    let t = UreqTransport;

    for (tag, expected) in [
        ("err400", MediaFailureKind::Network),
        ("err401", MediaFailureKind::InvalidKey),
        ("err403", MediaFailureKind::InvalidKey),
        ("err404", MediaFailureKind::Network),
        ("err429", MediaFailureKind::RateLimited),
        ("err500", MediaFailureKind::Network),
        ("badjson", MediaFailureKind::NotFound),
        ("emptyobj", MediaFailureKind::NotFound),
        ("badtypes", MediaFailureKind::NotFound),
    ] {
        let out = resolve_proxy(tag, &format!("{base}/p/{tag}"), "tok", &cands(tag), &t);
        assert!(
            matches!(out, SourceOutcome::Failed { kind, .. } if kind == expected),
            "{tag}: {out:?}"
        );
    }
    for tag in ["badjson", "emptyobj", "badtypes", "empty"] {
        assert!(matches!(
            resolve_steam_with_endpoints(tag, None, &cands(tag), &t, &ep),
            SourceOutcome::Failed {
                kind: MediaFailureKind::NotFound,
                ..
            }
        ));
        assert!(matches!(
            resolve_sgdb_with_endpoints(tag, None, "k", &cands(tag), &t, &ep),
            SourceOutcome::Failed {
                kind: MediaFailureKind::NotFound,
                ..
            }
        ));
        assert!(matches!(
            resolve_wikipedia_with_endpoints(tag, &cands(tag), &t, &ep),
            SourceOutcome::Failed {
                kind: MediaFailureKind::NotFound,
                ..
            }
        ));
    }
}

#[test]
fn real_ureq_transport_handles_timeouts_and_disconnects_and_default_endpoints_unchanged() {
    let (base, _) = spawn_mock_http(|path, _| {
        if path.contains("slow") {
            MockReply::SleepThen(400, 200, "{}".into())
        } else {
            MockReply::Disconnect
        }
    });
    let fast_timeout = TestUreqTransport::with_timeout(Duration::from_millis(120));
    let ep = ProviderEndpoints::for_mock_base(&base);
    let dir = std::env::temp_dir().join(format!("radial-api-timeout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let clock = FakeClock::new(1_700_000_000_000);
    let mut resolver = MediaResolver::load(
        MediaPaths::from_dir(dir.clone()),
        MediaCredentials::default(),
        &clock,
        &fast_timeout,
        &|_| {},
    )
    .with_endpoints(ep.clone());

    let res = resolver.resolve("uid_slow", "slow", None);
    assert_eq!(res.source, "Local", "timeout falls back cleanly to Local");
    assert!(matches!(
        resolve_steam_with_endpoints("drop", None, &cands("drop"), &fast_timeout, &ep),
        SourceOutcome::Failed {
            kind: MediaFailureKind::Network,
            ..
        }
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let defs = ProviderEndpoints::default();
    assert_eq!(defs.steam_store_base, "https://store.steampowered.com");
    assert_eq!(defs.twitch_oauth_url, "https://id.twitch.tv/oauth2/token");
    assert_eq!(defs.igdb_api_base, "https://api.igdb.com");
    assert_eq!(defs.sgdb_api_base, "https://www.steamgriddb.com");
    assert_eq!(defs.wikipedia_api_base, "https://en.wikipedia.org");
}
