//! Client mock-transport tests: Steam AppID exact match, title gate,
//! Fix Match override, SGDB image host allowlist, Retry-After backoff,
//! circuit breaker and the 100-game Worker-503 fixture library.

use radial_media::models::OverrideEntry;
use radial_media::time::FakeClock;
use radial_media::worker_client::{CircuitBreaker, CIRCUIT_FAILURE_THRESHOLD};
use std::collections::HashMap;
use std::sync::Mutex;

mod support;
use support::online::*;

#[test]
fn steam_appid_exact_match_bypasses_title_gate() {
    let dir = online_dir("steam-exact");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example/v1/match") {
            assert!(
                url.contains("steam=620"),
                "steam AppID sent to Worker: {url}"
            );
            // Deliberately different title: only the exact Steam match (score 1)
            // may be accepted for a known AppID.
            return ok(match_body(&[("42", "Different Localized Name", 1.0)]));
        }
        if url.contains("media.example/v1/game/42") {
            return ok(game_body(
                "42",
                "Portal 2",
                "IGDB summary",
                Some("co1"),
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
    let media = resolver.resolve("uid_exact", "Portal 2", Some("620"));
    assert_eq!(media.source, "IGDB");
    assert_eq!(media.igdb_game_id, "42");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn title_gate_rejects_wrong_candidate_then_keyless_steam_wins() {
    let dir = online_dir("title-gate");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example/v1/match") {
            return ok(match_body(&[("7", "Totally Different Game", 0.99)]));
        }
        if url.contains("media.example") {
            return not_found();
        }
        if url.contains("store.steampowered.com/api/storesearch") {
            return ok(steam_store_body(&[("620", "Portal 2")]));
        }
        if url.contains("store.steampowered.com/api/appdetails") {
            return ok(steam_app_body("620", "Portal 2", "Steam summary"));
        }
        not_found()
    });
    let sleep_fn = no_sleep(&clock);
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let media = resolver.resolve("uid_wrong", "Portal 2", None);
    assert_eq!(
        transport.count("/v1/game/"),
        0,
        "rejected candidate never fetched"
    );
    assert_eq!(media.source, "Steam");
    assert_eq!(media.app_id, "620");
    assert!(media.igdb_game_id.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fix_match_override_requests_only_the_chosen_igdb_id() {
    let dir = online_dir("fix-match");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example/v1/game/77") {
            return ok(game_body(
                "77",
                "Chosen Game",
                "Chosen summary",
                Some("co77"),
                &[],
            ));
        }
        if url.contains("store.steampowered.com/api/storesearch") {
            return not_found();
        }
        not_found()
    });
    let sleep_fn = no_sleep(&clock);
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let mut overrides = HashMap::new();
    overrides.insert(
        "uid_fix".to_owned(),
        OverrideEntry {
            app_id: String::new(),
            display_name: "Chosen Game".into(),
            igdb_game_id: "77".into(),
            steam_grid_db_game_id: String::new(),
        },
    );
    resolver.overrides = overrides;
    let media = resolver.resolve("uid_fix", "Raw Name", None);
    assert_eq!(media.igdb_game_id, "77");
    assert_eq!(media.source, "IGDB");
    assert!(media.cover_url.contains("/t_cover_big_2x/co77.jpg"));
    assert_eq!(transport.count("/v1/match"), 0, "override skips search");
    assert_eq!(transport.count("/v1/game/77"), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sgdb_image_hosts_are_allowlisted_and_bad_urls_are_dropped() {
    let dir = online_dir("hosts");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example/v1/sgdb/match") {
            return ok(sgdb_match_body("55", "Portal 2"));
        }
        if url.contains("media.example/v1/sgdb/art/55") {
            return ok(sgdb_art_body(
                "55",
                &[
                    ("https://evil.example/hero.png", 3840, 2160, 10.0),
                    ("https://cdn2.steamgriddb.com/hero/ok.png", 1920, 1080, 5.0),
                ],
                &[
                    ("https://evil.example/grid.png", 1024, 1536, 10.0),
                    ("https://cdn.steamgriddb.com/grid/ok.png", 600, 900, 6.0),
                ],
                &["https://evil.example/logo.png"],
            ));
        }
        if url.contains("store.steampowered.com/api/storesearch") {
            return not_found();
        }
        not_found()
    });
    let sleep_fn = no_sleep(&clock);
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let media = resolver.resolve("uid_hosts", "Portal 2", None);
    assert_eq!(media.cover_url, "https://cdn.steamgriddb.com/grid/ok.png");
    assert_eq!(media.hero_url, "https://cdn2.steamgriddb.com/hero/ok.png");
    assert!(media.logo_url.is_empty(), "logo from unlisted host dropped");
    let json = serde_json::to_string(&media).unwrap();
    assert!(
        !json.contains("evil.example"),
        "unlisted host never enters result"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn worker_retry_after_backoff_and_circuit_breaker_fail_open() {
    let dir = online_dir("resilience");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example/v1/match") {
            // Always 503: the resolver retries twice, records a circuit
            // failure and then continues with keyless sources.
            return status(503, Some(1));
        }
        if url.contains("media.example") {
            return status(503, None);
        }
        if url.contains("store.steampowered.com/api/storesearch") {
            return ok(steam_store_body(&[("620", "Portal 2")]));
        }
        if url.contains("store.steampowered.com/api/appdetails") {
            return ok(steam_app_body("620", "Portal 2", "Steam summary"));
        }
        not_found()
    });
    let sleeps = Mutex::new(Vec::new());
    let sleep_fn = |ms: i64| {
        sleeps.lock().unwrap().push(ms);
        clock.advance_ms(ms);
    };
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let media = resolver.resolve("uid_retry", "Portal 2", Some("620"));
    assert_eq!(media.source, "Steam", "503 fails open to keyless sources");
    let recorded = sleeps.lock().unwrap().clone();
    assert!(
        recorded.iter().any(|ms| *ms >= 1000),
        "Retry-After: 1 honored before retry: {recorded:?}"
    );
    assert!(
        recorded.iter().all(|ms| *ms <= 5_000),
        "no long blocking waits: {recorded:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Circuit breaker: after three consecutive failed Worker requests the
    // Worker is skipped entirely for 10 minutes.
    let breaker = CircuitBreaker::new();
    let t0 = 1_700_000_000_000;
    for _ in 0..CIRCUIT_FAILURE_THRESHOLD {
        breaker.record_failure(t0);
    }
    assert!(breaker.is_open(t0));
    assert!(!breaker.allow(t0 + 60_000));
    assert_eq!(breaker.retry_in_ms(t0), 10 * 60_000);
    assert!(
        breaker.allow(t0 + 10 * 60_000),
        "half-open probe after 10 minutes"
    );
    breaker.record_failure(t0 + 10 * 60_000);
    assert!(breaker.is_open(t0 + 10 * 60_000), "probe failure re-opens");
}

#[test]
fn hundred_game_library_survives_worker_503_with_keyless_or_designed_results() {
    let dir = online_dir("hundred-games");
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = RouteMock::new(|url| {
        if url.contains("media.example") {
            return status(503, None);
        }
        if url.contains("store.steampowered.com/api/storesearch") {
            // Even-numbered fixtures have a keyless Steam match; odd ones do not.
            let number: u32 = url
                .rsplit("term=Fixture%20Game%20")
                .next()
                .and_then(|tail| tail.split('&').next())
                .and_then(|digits| digits.parse().ok())
                .unwrap_or(0);
            if number.is_multiple_of(2) {
                return ok(steam_store_body(&[(
                    &format!("{}", 10_000 + number),
                    &format!("Fixture Game {number}"),
                )]));
            }
            return ok(steam_store_body(&[]));
        }
        if url.contains("store.steampowered.com/api/appdetails") {
            let app_id = url
                .split("appids=")
                .nth(1)
                .and_then(|tail| tail.split('&').next())
                .unwrap_or("0");
            let number = app_id.parse::<u32>().unwrap_or(10_000) - 10_000;
            return ok(steam_app_body(
                app_id,
                &format!("Fixture Game {number}"),
                "Steam fixture description",
            ));
        }
        not_found()
    });
    let sleep_fn = no_sleep(&clock);
    let mut resolver = load_resolver(&dir, &clock, &transport, &sleep_fn, online_config());
    let mut steam_results = 0;
    let mut designed_fallbacks = 0;
    for number in 1..=100u32 {
        let uid = format!("Fixture_{number}");
        let name = format!("Fixture Game {number}");
        let media = resolver.resolve(&uid, &name, None);
        let has_result = media.has_image() || media.source == "Local";
        assert!(
            has_result,
            "game {number} must still get a result: {media:?}"
        );
        if media.source == "Steam" && media.has_image() {
            steam_results += 1;
        } else if media.source == "Local" {
            designed_fallbacks += 1;
        }
    }
    assert_eq!(steam_results + designed_fallbacks, 100);
    assert_eq!(
        steam_results, 50,
        "even fixtures resolve from keyless Steam"
    );
    assert_eq!(
        designed_fallbacks, 50,
        "odd fixtures use the designed fallback"
    );

    // The circuit opened early: the Worker was not called for every game.
    let worker_calls = transport.count("media.example");
    assert!(
        worker_calls < 20,
        "circuit breaker bounds Worker calls across 100 games, got {worker_calls}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
