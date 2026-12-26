use super::*;
use crate::failure_cache::MediaFailureKind;
use crate::models::{HttpResponse, HttpTransport};
use crate::online::OnlineMediaConfig;
use crate::sources::endpoints::ProviderEndpoints;
use crate::sources::SourceOutcome;
use crate::time::{Clock, FakeClock};
use crate::worker_client::CircuitBreaker;
use radial_core::naming::NameCandidateGenerator;
use std::collections::VecDeque;
use std::sync::Mutex;

#[derive(Default)]
struct MockHttp {
    replies: Mutex<VecDeque<HttpResponse>>,
    urls: Mutex<Vec<String>>,
}

impl MockHttp {
    fn push(&self, status: u16, body: &str) {
        self.replies.lock().unwrap().push_back(HttpResponse {
            status,
            body: body.to_owned(),
            retry_after_secs: None,
        });
    }

    fn urls(&self) -> Vec<String> {
        self.urls.lock().unwrap().clone()
    }
}

impl HttpTransport for MockHttp {
    fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        self.urls.lock().unwrap().push(url.to_owned());
        Ok(self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(HttpResponse {
                status: 404,
                body: String::from(r#"{"schema":1,"error":"not_found"}"#),
                retry_after_secs: None,
            }))
    }

    fn post(
        &self,
        _url: &str,
        _headers: &[(&str, &str)],
        _body: &str,
    ) -> Result<HttpResponse, String> {
        Err("unused".to_owned())
    }
}

fn online() -> OnlineMediaConfig {
    OnlineMediaConfig {
        enabled: true,
        worker_url: "https://media.example".into(),
        install_id: "install-1234".into(),
    }
}

fn game_json() -> &'static str {
    r#"{
        "schema": 1, "id": "42", "name": "Portal 2", "summary": "Think with portals.",
        "genres": ["Puzzle", "Platformer"], "releaseYear": 2011,
        "developers": ["Valve"], "publishers": ["Valve"],
        "cover": {"imageId": "co1234"},
        "artworks": [{"imageId": "art1", "width": 1920, "height": 1080}, {"imageId": "../bad", "width": 10, "height": 10}],
        "screenshots": [{"imageId": "shot1", "width": 1280, "height": 720}],
        "url": "https://www.igdb.com/games/portal-2"
    }"#
}

#[allow(clippy::too_many_arguments)]
fn igdb<'a>(
    transport: &'a MockHttp,
    clock: &'a FakeClock,
    breaker: &'a CircuitBreaker,
    candidates: &'a [radial_core::naming::NameCandidate],
    override_id: Option<&'a str>,
    stored_id: Option<&'a str>,
    steam: Option<&'a str>,
    online_cfg: &'a OnlineMediaConfig,
) -> SourceOutcome {
    let endpoints = ProviderEndpoints::default();
    let sleep_fn = |_ms: i64| {};
    resolve_worker_igdb(
        "Portal 2",
        override_id,
        stored_id,
        steam,
        candidates,
        online_cfg,
        transport,
        clock,
        &sleep_fn,
        breaker,
        &endpoints,
    )
}

#[test]
fn igdb_match_uses_steam_exact_candidate_then_fetches_game_and_normalizes() {
    let transport = MockHttp::default();
    transport.push(
        200,
        r#"{"schema":1,"candidates":[{"id":"42","name":"Portal 2","releaseYear":2011,"score":1}]}"#,
    );
    transport.push(200, game_json());
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Portal 2"), 6);
    let outcome = igdb(
        &transport,
        &clock,
        &breaker,
        &candidates,
        None,
        None,
        Some("620"),
        &online(),
    );
    let media = match outcome {
        SourceOutcome::Found(media) => media,
        other => panic!("expected Found, got {other:?}"),
    };
    assert_eq!(media.igdb_game_id, "42");
    assert_eq!(media.source, "IGDB");
    assert_eq!(media.title, "Portal 2");
    assert_eq!(media.description, "Think with portals.");
    assert_eq!(media.genre, "Puzzle, Platformer");
    assert_eq!(media.igdb_url, "https://www.igdb.com/games/portal-2");
    assert_eq!(
        media.cover_url,
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1234.jpg"
    );
    assert_eq!(media.portrait_candidates.len(), 1);
    assert_eq!(media.portrait_candidates[0].width, 528);
    assert_eq!(
        media.background_candidates.len(),
        2,
        "malformed image id dropped"
    );
    assert_eq!(
        media.background_candidates[0].url,
        "https://images.igdb.com/igdb/image/upload/t_1080p/art1.jpg"
    );
    let urls = transport.urls();
    assert!(
        urls[0].contains("/v1/match?title=Portal%202&steam=620"),
        "{urls:?}"
    );
    assert!(urls[1].ends_with("/v1/game/42"));
}

#[test]
fn stored_igdb_id_calls_only_game_endpoint_and_404_falls_back_to_search() {
    let transport = MockHttp::default();
    transport.push(200, game_json());
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Portal 2"), 6);
    let outcome = igdb(
        &transport,
        &clock,
        &breaker,
        &candidates,
        None,
        Some("42"),
        None,
        &online(),
    );
    assert!(matches!(outcome, SourceOutcome::Found(m) if m.igdb_game_id == "42"));
    assert_eq!(transport.urls(), vec!["https://media.example/v1/game/42"]);

    let stale = MockHttp::default();
    stale.push(404, r#"{"schema":1,"error":"not_found"}"#);
    stale.push(
        200,
        r#"{"schema":1,"candidates":[{"id":"42","name":"Portal 2","score":0.95}]}"#,
    );
    stale.push(200, game_json());
    let outcome = igdb(
        &stale,
        &clock,
        &breaker,
        &candidates,
        None,
        Some("999"),
        None,
        &online(),
    );
    assert!(matches!(outcome, SourceOutcome::Found(m) if m.igdb_game_id == "42"));
    assert_eq!(stale.urls().len(), 3);
    assert!(stale.urls()[1].starts_with("https://media.example/v1/match?title=Portal%202"));
}

#[test]
fn title_gate_rejects_wrong_candidate_and_never_requests_its_game() {
    let transport = MockHttp::default();
    transport.push(
        200,
        r#"{"schema":1,"candidates":[{"id":"7","name":"Totally Different Game","score":0.99}]}"#,
    );
    let clock = FakeClock::new(1_700_000_000_000);
    let breaker = CircuitBreaker::new();
    let candidates = NameCandidateGenerator::generate(Some("Portal 2"), 6);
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
            kind: MediaFailureKind::NotFound,
            ..
        }
    ));
    let urls = transport.urls();
    assert!(!urls.is_empty());
    assert!(
        !urls.iter().any(|u| u.contains("/v1/game/")),
        "rejected candidate gets no /v1/game call: {urls:?}"
    );
}

#[path = "worker_sgdb_tests.rs"]
mod sgdb_tests;

#[path = "worker_sticky_tests.rs"]
mod sticky_tests;
