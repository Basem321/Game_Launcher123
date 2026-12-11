use radial_media::sources::igdb::IgdbClientState;
use radial_media::time::FakeClock;

mod support;
use support::MockTransport;

#[test]
fn igdb_token_rebinds_on_secret_rotation_and_honors_retry_after() {
    // BUG-062/061: secret rotation with the same client id must fetch
    // a fresh token; a 429 Retry-After must drive the backoff sleep.
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = MockTransport::default();
    transport.push_post(
        "oauth2/token",
        200,
        r#"{"access_token":"tok1","expires_in":3600}"#,
    );
    transport.push_post(
        "oauth2/token",
        200,
        r#"{"access_token":"tok2","expires_in":3600}"#,
    );
    let mut state = IgdbClientState::default();
    let t1 = state
        .ensure_token("cid", "secret-one", &clock, &transport)
        .unwrap();
    assert_eq!(t1, "tok1");
    // Same secret: cached, no second fetch.
    let t1b = state
        .ensure_token("cid", "secret-one", &clock, &transport)
        .unwrap();
    assert_eq!(t1b, "tok1");
    // Rotated secret, same id: must re-fetch.
    let t2 = state
        .ensure_token("cid", "secret-two", &clock, &transport)
        .unwrap();
    assert_eq!(t2, "tok2");

    // Retry-After drives the sleep on 429 (bounded at 30s).
    transport.push_post_retry_after("api.igdb.com/v4/games", 429, "", Some(2));
    transport.push_post("api.igdb.com/v4/games", 200, "[]");
    let sleeps = std::sync::Mutex::new(Vec::new());
    let sleep_rec = |ms: i64| {
        sleeps.lock().unwrap().push(ms);
        clock.advance_ms(ms);
    };
    let resp = state
        .post_with_rate_limit(
            "https://api.igdb.com/v4/games",
            "fields name;",
            "cid",
            &t2,
            &clock,
            &sleep_rec,
            &transport,
        )
        .unwrap();
    assert_eq!(resp.status, 200);
    assert!(
        sleeps.lock().unwrap().iter().any(|ms| *ms >= 2000),
        "Retry-After: 2 must sleep >=2000ms, got {:?}",
        sleeps.lock().unwrap()
    );
    // Headers/body were recorded (BUG-085 mock fidelity).
    let requests = transport.requests.lock().unwrap();
    assert!(requests.iter().any(|(_, headers, _)| headers
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("Authorization") && v == "Bearer tok2")));
    drop(requests);
    transport.assert_no_unmatched();
    assert_eq!(transport.pending_count(), 0);
}
