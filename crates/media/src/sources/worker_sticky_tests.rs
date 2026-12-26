//! No-network tests for stored-ID validation, SGDB query fallback, 429 fail-fast,
//! manual override trust, and official-first SGDB art ranking.

use super::*;

fn igdb_game(id: &str, name: &str) -> String {
    format!(
        r#"{{"schema":1,"id":"{id}","name":"{name}","summary":"Summary","cover":{{"imageId":"co{id}"}}}}"#
    )
}

fn sgdb_art(id: &str) -> String {
    format!(
        r#"{{"schema":1,"gameId":"{id}","heroes":[],"grids":[{{"url":"https://cdn.steamgriddb.com/grid/{id}.png","width":600,"height":900,"score":0,"style":"official"}}],"logos":[]}}"#
    )
}

#[test]
fn igdb_stale_stored_id_rejected_then_search_finds_mouthwashing() {
    let transport = MockHttp::default();
    transport.push(200, &igdb_game("111", "Yawning Animal"));
    transport.push(404, r#"{"schema":1,"error":"not_found"}"#);
    transport.push(
        200,
        r#"{"schema":1,"candidates":[{"id":"999","name":"Mouthwashing","score":0.95}]}"#,
    );
    transport.push(200, &igdb_game("999", "Mouthwashing"));
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Mouth washing"), 6);
    let sleep = |_ms: i64| {};
    let endpoints = ProviderEndpoints::default();
    let outcome = resolve_worker_igdb(
        "Mouth washing",
        None,
        Some("111"),
        Some("2475490"),
        &candidates,
        &online(),
        &transport,
        &clock,
        &sleep,
        &breaker,
        &endpoints,
    );
    let SourceOutcome::Found(media) = outcome else {
        panic!("expected Found Mouthwashing, got {outcome:?}");
    };
    assert_eq!(media.igdb_game_id, "999");
    assert_eq!(media.title, "Mouthwashing");
    let urls = transport.urls();
    assert!(urls[0].ends_with("/v1/game/111"), "{urls:?}");
    assert!(urls[1].contains("title=Mouth%20washing"), "{urls:?}");
    assert!(
        urls.iter().any(|u| u.contains("title=Mouthwashing")),
        "{urls:?}"
    );
    assert!(urls.last().unwrap().ends_with("/v1/game/999"));
}

#[test]
fn igdb_manual_override_bypasses_title_gate() {
    let transport = MockHttp::default();
    transport.push(200, &igdb_game("555", "Totally Different Manual Pick"));
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Mouth washing"), 6);
    let sleep = |_ms: i64| {};
    let endpoints = ProviderEndpoints::default();
    let outcome = resolve_worker_igdb(
        "Mouth washing",
        Some("555"),
        Some("111"),
        None,
        &candidates,
        &online(),
        &transport,
        &clock,
        &sleep,
        &breaker,
        &endpoints,
    );
    assert!(matches!(outcome, SourceOutcome::Found(m) if m.igdb_game_id == "555"));
    assert_eq!(transport.urls(), vec!["https://media.example/v1/game/555"]);
}

#[test]
fn sgdb_tries_full_then_joined_query_and_never_unvalidated_stored() {
    let transport = MockHttp::default();
    transport.push(404, r#"{"schema":1,"error":"not_found"}"#);
    transport.push(
        200,
        r#"{"schema":1,"gameId":"5426126","name":"Mouthwashing"}"#,
    );
    transport.push(200, &sgdb_art("5426126"));
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Mouth washing"), 6);
    let sleep = |_ms: i64| {};
    let outcome = resolve_worker_sgdb(
        "Mouth washing",
        None,
        Some("88888"),
        None,
        &candidates,
        &online(),
        &transport,
        &clock,
        &sleep,
        &breaker,
    );
    let SourceOutcome::Found(media) = outcome else {
        panic!("expected SGDB Found, got {outcome:?}");
    };
    assert_eq!(media.steam_grid_db_game_id, "5426126");
    let urls = transport.urls();
    assert_eq!(urls.len(), 3, "{urls:?}");
    assert!(
        urls[0].contains("/v1/sgdb/match?title=Mouth%20washing"),
        "{urls:?}"
    );
    assert!(
        urls[1].contains("/v1/sgdb/match?title=Mouthwashing"),
        "{urls:?}"
    );
    assert!(urls[2].ends_with("/v1/sgdb/art/5426126"), "{urls:?}");
}

#[test]
fn sgdb_429_returns_ratelimited_immediately_without_next_query() {
    let transport = MockHttp::default();
    for _ in 0..6 {
        transport.push(429, r#"{"schema":1,"error":"rate_limited"}"#);
    }
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Mouth washing"), 6);
    let sleep = |_ms: i64| {};
    let outcome = resolve_worker_sgdb(
        "Mouth washing",
        None,
        None,
        None,
        &candidates,
        &online(),
        &transport,
        &clock,
        &sleep,
        &breaker,
    );
    assert!(matches!(
        outcome,
        SourceOutcome::Failed {
            kind: MediaFailureKind::RateLimited,
            ..
        }
    ));
    let urls = transport.urls();
    assert_eq!(
        urls.len(),
        3,
        "WorkerClient retries once (3 attempts) only: {urls:?}"
    );
    assert!(urls.iter().all(|u| u.contains("title=Mouth%20washing")));
}

#[test]
fn sgdb_manual_override_id_goes_straight_to_art() {
    let transport = MockHttp::default();
    transport.push(200, &sgdb_art("777"));
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Mouth washing"), 6);
    let sleep = |_ms: i64| {};
    let outcome = resolve_worker_sgdb(
        "Mouth washing",
        Some("777"),
        Some("888"),
        None,
        &candidates,
        &online(),
        &transport,
        &clock,
        &sleep,
        &breaker,
    );
    assert!(matches!(outcome, SourceOutcome::Found(m) if m.steam_grid_db_game_id == "777"));
    assert!(transport.urls()[0].ends_with("/v1/sgdb/art/777"));
}

#[test]
fn sgdb_official_style_ranked_before_alternate_at_equal_score() {
    let art = r#"{
        "schema": 1, "gameId": "55",
        "heroes": [],
        "grids": [
            {"url":"https://cdn.steamgriddb.com/grid/alt1.png","width":600,"height":900,"score":0,"style":"alternate"},
            {"url":"https://cdn.steamgriddb.com/grid/off1.png","width":600,"height":900,"score":0,"style":"official"},
            {"url":"https://cdn.steamgriddb.com/grid/alt2.png","width":600,"height":900,"score":0,"style":"alternate"},
            {"url":"https://cdn.steamgriddb.com/grid/off2.png","width":600,"height":900,"score":0,"style":"official"},
            {"url":"https://evil.example/bad.png","width":600,"height":900,"score":9,"style":"official"}
        ],
        "logos": []
    }"#;
    let media = crate::worker_parse_sgdb::parse_sgdb_art(&serde_json::from_str(art).unwrap(), "55")
        .expect("art parsed");
    let urls: Vec<&str> = media
        .portrait_candidates
        .iter()
        .map(|c| c.url.as_str())
        .collect();
    assert_eq!(
        urls,
        vec![
            "https://cdn.steamgriddb.com/grid/off1.png",
            "https://cdn.steamgriddb.com/grid/off2.png",
            "https://cdn.steamgriddb.com/grid/alt1.png",
            "https://cdn.steamgriddb.com/grid/alt2.png",
        ]
    );
}
