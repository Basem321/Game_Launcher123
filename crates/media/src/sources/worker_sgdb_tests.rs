use super::*;

#[test]
fn sgdb_match_and_art_filter_hosts_and_map_candidates() {
    let transport = MockHttp::default();
    transport.push(200, r#"{"schema":1,"gameId":"55","name":"Portal 2"}"#);
    transport.push(
        200,
        r#"{
            "schema": 1, "gameId": "55",
            "heroes": [
                {"url": "https://cdn2.steamgriddb.com/hero/ok.png", "width": 1920, "height": 1080, "score": 8, "style": "no_logo"},
                {"url": "https://evil.example/hero.png", "width": 1920, "height": 1080, "score": 10, "style": "no_logo"}
            ],
            "grids": [{"url": "https://cdn.steamgriddb.com/grid/ok.png", "width": 600, "height": 900, "score": 7, "style": "alternate"}],
            "logos": [{"url": "https://cdn2.steamgriddb.com/logo/ok.png", "width": 500, "height": 200, "score": 6, "style": "official"}]
        }"#,
    );
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Portal 2"), 6);
    let sleep_fn = |_ms: i64| {};
    let outcome = resolve_worker_sgdb(
        "Portal 2",
        None,
        None,
        Some("620"),
        &candidates,
        &online(),
        &transport,
        &clock,
        &sleep_fn,
        &breaker,
    );
    let media = match outcome {
        SourceOutcome::Found(media) => media,
        other => panic!("expected Found, got {other:?}"),
    };
    assert_eq!(media.source, "SteamGridDB");
    assert_eq!(media.steam_grid_db_game_id, "55");
    assert_eq!(media.background_candidates.len(), 1);
    assert_eq!(media.portrait_candidates.len(), 1);
    assert!(media.logo_url.ends_with("/logo/ok.png"));
    let urls = transport.urls();
    assert!(urls[0].contains("/v1/sgdb/match?title=Portal%202&steam=620"));
    assert!(urls[1].ends_with("/v1/sgdb/art/55"));
}

#[test]
fn disabled_service_skips_and_upstream_503_is_failed_transient() {
    let transport = MockHttp::default();
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Portal 2"), 6);
    let disabled = OnlineMediaConfig::default();
    let outcome = igdb(
        &transport,
        &clock,
        &breaker,
        &candidates,
        None,
        None,
        None,
        &disabled,
    );
    assert!(matches!(outcome, SourceOutcome::Skipped { .. }));
    assert!(transport.urls().is_empty());

    for _ in 0..6 {
        transport.push(503, r#"{"schema":1,"error":"busy"}"#);
    }
    let outcome = igdb(
        &transport,
        &clock,
        &breaker,
        &candidates,
        None,
        None,
        None,
        &online(),
    );
    assert!(matches!(
        outcome,
        SourceOutcome::Failed {
            kind: MediaFailureKind::Network,
            ..
        }
    ));
    assert!(breaker.consecutive_failures() >= 1);

    // An open circuit skips the Worker without touching the transport.
    for _ in 0..3 {
        breaker.record_failure(clock.now_unix_ms());
    }
    assert!(breaker.is_open(clock.now_unix_ms()));
    let urls_before = transport.urls().len();
    let outcome = igdb(
        &transport,
        &clock,
        &breaker,
        &candidates,
        None,
        None,
        None,
        &online(),
    );
    assert!(
        matches!(outcome, SourceOutcome::Skipped { reason } if reason.contains("circuit open"))
    );
    assert_eq!(transport.urls().len(), urls_before);
}
