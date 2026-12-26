//! Regression tests (no network) for first-install matching, Wikipedia game
//! gate, and hashed Steam portrait URLs.

use crate::failure_cache::MediaFailureKind;
use crate::models::{HttpResponse, HttpTransport};
use crate::sources::endpoints::ProviderEndpoints;
use crate::sources::steam::resolve_steam_queued;
use crate::sources::wikipedia::{is_wikipedia_video_game, resolve_wikipedia_with_endpoints};
use crate::sources::SourceOutcome;
use crate::steam_queue::{parse_browse_item_assets, SteamRequestQueue};
use crate::time::FakeClock;
use radial_core::naming::NameCandidateGenerator;
use std::sync::Mutex;

type FakeHandler = Box<dyn Fn(&str) -> Result<HttpResponse, String> + Send + Sync>;

pub(super) struct FakeHttp {
    handler: FakeHandler,
    seen: Mutex<Vec<String>>,
}

impl FakeHttp {
    pub(super) fn new(
        f: impl Fn(&str) -> Result<HttpResponse, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            handler: Box::new(f),
            seen: Mutex::new(Vec::new()),
        }
    }
    pub(super) fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl HttpTransport for FakeHttp {
    fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        self.seen.lock().unwrap().push(url.to_owned());
        (self.handler)(url)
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

pub(super) fn ok_json(body: &str) -> Result<HttpResponse, String> {
    Ok(HttpResponse {
        status: 200,
        body: body.to_owned(),
        retry_after_secs: None,
    })
}

pub(super) fn status(code: u16, retry_after_secs: Option<u64>) -> Result<HttpResponse, String> {
    Ok(HttpResponse {
        status: code,
        body: String::new(),
        retry_after_secs,
    })
}

#[test]
fn wikipedia_rejects_lion_mouth_and_disambiguation_accepts_video_game() {
    let lion = serde_json::json!({
        "type": "standard",
        "title": "Mouth",
        "description": "First portion of the alimentary canal that receives food",
        "extract": "In human anatomy, the mouth is the first portion of the alimentary canal.",
        "originalimage": { "source": "https://upload.wikimedia.org/lion.jpg" }
    });
    let disambig = serde_json::json!({
        "type": "standard",
        "title": "Mouthwashing",
        "description": "Topics referred to by the same term",
        "extract": "Mouthwashing may refer to: Mouthwashing (video game)"
    });
    let game = serde_json::json!({
        "type": "standard",
        "title": "Mouthwashing (video game)",
        "description": "2024 psychological horror video game",
        "extract": "Mouthwashing is a 2024 first-person psychological horror game developed by Wrong Organ.",
        "originalimage": { "source": "https://upload.wikimedia.org/mouthwashing.jpg" }
    });
    assert!(!is_wikipedia_video_game(&lion));
    assert!(!is_wikipedia_video_game(&disambig));
    assert!(is_wikipedia_video_game(&game));

    let http = FakeHttp::new(move |url| {
        if url.ends_with("/Mouth") {
            ok_json(&lion.to_string())
        } else if url.ends_with("/Mouthwashing") {
            ok_json(&disambig.to_string())
        } else if url.ends_with("/Mouthwashing_(video_game)")
            || url.ends_with("/Mouthwashing_%28video_game%29")
        {
            ok_json(&game.to_string())
        } else {
            status(404, None)
        }
    });
    let endpoints = ProviderEndpoints::for_mock_base("http://mock");
    let candidates = NameCandidateGenerator::generate(Some("Mouth washing"), 6);
    let outcome = resolve_wikipedia_with_endpoints("Mouth washing", &candidates, &http, &endpoints);
    match outcome {
        SourceOutcome::Found(media) => {
            assert_eq!(media.title, "Mouthwashing (video game)");
            assert!(media.hero_url.contains("mouthwashing.jpg"));
        }
        other => panic!("expected Mouthwashing video game page, got {other:?}"),
    }
}

#[test]
fn steam_matches_joined_mouthwashing_and_rejects_single_words() {
    let http = FakeHttp::new(|url| {
        if url.contains("term=Mouthwashing") {
            ok_json(r#"{"items":[{"id":2475490,"name":"Mouthwashing"}]}"#)
        } else if url.contains("term=Mouth%20washing") || url.contains("term=Mouth") {
            ok_json(r#"{"items":[{"id":999,"name":"Mouth"}]}"#)
        } else if url.contains("appids=2475490") {
            ok_json(
                r#"{"2475490":{"success":true,"data":{"name":"Mouthwashing","header_image":"https://cdn.akamai.steamstatic.com/steam/apps/2475490/header.jpg"}}}"#,
            )
        } else if url.contains("IStoreBrowseService/GetItems") {
            ok_json(
                r#"{"response":{"store_items":[{"appid":2475490,"assets":{"asset_url_format":"steam/apps/2475490/${FILENAME}?t=1","library_capsule":"abc123/library_capsule.jpg","library_capsule_2x":"abc123/library_capsule_2x.jpg"}}]}}"#,
            )
        } else {
            status(404, None)
        }
    });
    let endpoints = ProviderEndpoints::for_mock_base("http://mock");
    let queue = SteamRequestQueue::new();
    let clock = FakeClock::new(1_700_000_000_000);
    let candidates = NameCandidateGenerator::generate(Some("Mouth washing"), 6);
    let out = resolve_steam_queued(
        "Mouth washing",
        None,
        &candidates,
        &http,
        &endpoints,
        &queue,
        &clock,
        &|_| {},
    );
    let SourceOutcome::Found(media) = out else {
        panic!("expected Found for Mouthwashing");
    };
    assert_eq!(media.app_id, "2475490");
    assert!(
        media.portrait_candidates[0]
            .url
            .contains("/store_item_assets/steam/apps/2475490/abc123/library_capsule_2x.jpg"),
        "hashed capsule 2x must be first: {:?}",
        media.portrait_candidates
    );
    let rl_http = FakeHttp::new(|_| ok_json(r#"{"items":[{"id":777,"name":"Radial"}]}"#));
    let rl_cands = NameCandidateGenerator::generate(Some("Radial Launcher"), 6);
    let rl_out = resolve_steam_queued(
        "Radial Launcher",
        None,
        &rl_cands,
        &rl_http,
        &endpoints,
        &SteamRequestQueue::new(),
        &clock,
        &|_| {},
    );
    assert!(matches!(
        rl_out,
        SourceOutcome::Failed {
            kind: MediaFailureKind::NotFound,
            ..
        }
    ));
}

#[test]
fn browse_assets_parser_extracts_hashed_capsule_urls_and_rejects_traversal() {
    let payload = serde_json::json!({
        "response": {
            "store_items": [{
                "appid": 2406770,
                "assets": {
                    "asset_url_format": "steam/apps/2406770/${FILENAME}?t=1797531809",
                    "library_capsule": "06a9a892984dab02424e2cd2c3a49fea6466c9be/library_capsule.jpg",
                    "library_capsule_2x": "../evil.jpg"
                }
            }]
        }
    });
    let assets =
        parse_browse_item_assets(&payload, "2406770", "https://shared.akamai.steamstatic.com")
            .unwrap();
    assert_eq!(
        assets.library_capsule.as_deref(),
        Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/2406770/06a9a892984dab02424e2cd2c3a49fea6466c9be/library_capsule.jpg?t=1797531809")
    );
    assert!(assets.library_capsule_2x.is_none());
}

#[test]
fn demo_and_one_word_wrong_matches_are_rejected_on_steam_and_title_gate() {
    use crate::sources::is_title_match;
    use crate::sources::steam::resolve_steam_queued;
    use crate::sources::SourceOutcome;
    assert!(!is_title_match("Fart Together Demo", "Demo", false));
    assert!(!is_title_match("Fart Together Demo", "Demo", true));
    assert!(!is_title_match(
        "Fart Together Demo",
        "Fart Together",
        false
    ));
    assert!(!is_title_match("Mouth washing", "Mouth", false));
    assert!(!is_title_match("Radial Launcher", "Radial", false));
    assert!(is_title_match("Mouth washing", "Mouthwashing", false));

    let http = FakeHttp::new(|url| {
        if url.contains("appids=5208630") {
            ok_json(r#"{"5208630":{"success":false}}"#)
        } else if url.contains("term=Fart%20Together%20Demo") {
            ok_json(r#"{"total":0,"items":[]}"#)
        } else if url.contains("term=Fart%20Together") {
            ok_json(r#"{"total":1,"items":[{"id":5117550,"name":"Fart Together"}]}"#)
        } else {
            ok_json(r#"{"response":{"store_items":[]}}"#)
        }
    });
    let cands = NameCandidateGenerator::generate(Some("Fart Together Demo"), 6);
    let out = resolve_steam_queued(
        "Fart Together Demo",
        Some("5208630"),
        &cands,
        &http,
        &ProviderEndpoints::for_mock_base("http://mock"),
        &SteamRequestQueue::new(),
        &FakeClock::new(1_700_000_000_000),
        &|_| {},
    );
    assert!(
        matches!(out, SourceOutcome::Failed { .. }),
        "delisted demo must not steal full-game 5117550"
    );
}

#[path = "first_install_cache_tests.rs"]
mod cache_tests;
#[path = "media_regression_tests.rs"]
mod regression_tests;
