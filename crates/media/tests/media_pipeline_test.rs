use radial_core::naming::{NameCandidateGenerator, TitleSanity};
use radial_media::cache::{
    load_media_cache, load_overrides, load_resolution_cache, save_media_cache, save_overrides,
    save_resolution_cache, validate_image_size, MediaPaths, MAX_IMAGE_BYTES,
};
use radial_media::failure_cache::{MediaFailureCache, MediaFailureKind};
use radial_media::models::{
    CachedResolution, HttpResponse, HttpTransport, MediaCredentials, MediaResult, OverrideEntry,
};
use radial_media::resolver::MediaResolver;
use radial_media::time::{parse_iso_utc_ms, FakeClock};
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Default)]
struct MockTransport {
    responses: Mutex<VecDeque<(String, Result<HttpResponse, String>)>>,
    calls: Mutex<Vec<String>>,
}

impl MockTransport {
    fn push_get(&self, contains: &str, status: u16, body: &str) {
        self.responses.lock().unwrap().push_back((
            contains.to_owned(),
            Ok(HttpResponse {
                status,
                body: body.to_owned(),
            }),
        ));
    }

    fn push_post(&self, contains: &str, status: u16, body: &str) {
        self.push_get(contains, status, body);
    }

    fn take_matching(&self, url: &str) -> Result<HttpResponse, String> {
        self.calls.lock().unwrap().push(url.to_owned());
        let mut q = self.responses.lock().unwrap();
        if let Some(pos) = q.iter().position(|(pat, _)| url.contains(pat)) {
            let (_, res) = q.remove(pos).unwrap();
            return res;
        }
        Ok(HttpResponse {
            status: 404,
            body: String::new(),
        })
    }
}

impl HttpTransport for MockTransport {
    fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        self.take_matching(url)
    }

    fn post(
        &self,
        url: &str,
        _headers: &[(&str, &str)],
        _body: &str,
    ) -> Result<HttpResponse, String> {
        self.take_matching(url)
    }
}

fn test_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-media")
        .join(name)
}

#[test]
fn round_trips_csharp_cache_schemas() {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Fixture {
        media_cache: HashMap<String, MediaResult>,
        overrides: HashMap<String, OverrideEntry>,
        resolution_cache: HashMap<String, CachedResolution>,
    }
    let raw = include_str!("../../../tests/fixtures/media_cache_roundtrip.json");
    let fixture: Fixture = serde_json::from_str(raw).unwrap();
    let dir = test_dir("roundtrip");
    let _ = fs::remove_dir_all(&dir);
    let paths = MediaPaths::from_dir(dir.clone());
    let now = parse_iso_utc_ms("2026-12-02T10:00:00.000Z").unwrap();
    let clock = FakeClock::new(now);

    save_media_cache(&paths.cache_file, &fixture.media_cache).unwrap();
    save_overrides(&paths.overrides_file, &fixture.overrides).unwrap();
    save_resolution_cache(&paths.resolution_cache_file, &fixture.resolution_cache).unwrap();

    let loaded_media = load_media_cache(&paths.cache_file, &clock);
    assert_eq!(loaded_media.get("GameOne").unwrap().app_id, "100001");
    let loaded_ov = load_overrides(&paths.overrides_file);
    assert_eq!(
        loaded_ov.get("FolderScan_GameOne").unwrap().igdb_game_id,
        "200002"
    );
    let loaded_res = load_resolution_cache(&paths.resolution_cache_file, &clock);
    assert_eq!(
        loaded_res
            .get("FolderScan_GameOne")
            .unwrap()
            .app_id
            .as_deref(),
        Some("100001")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ttls_and_size_limits_follow_contract() {
    let dir = test_dir("ttls");
    let _ = fs::remove_dir_all(&dir);
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(parse_iso_utc_ms("2026-12-01T00:00:00.000Z").unwrap());

    assert!(validate_image_size(&vec![0u8; MAX_IMAGE_BYTES]).is_ok());
    assert!(validate_image_size(&vec![0u8; MAX_IMAGE_BYTES + 1]).is_err());

    let mut fc = MediaFailureCache::default();
    fc.record("uid1", "Steam", MediaFailureKind::NotFound, &clock);
    fc.record("uid1", "IGDB", MediaFailureKind::RateLimited, &clock);
    assert!(fc.is_blocked("uid1", "Steam", &clock).is_some());
    assert!(fc.is_blocked("uid1", "IGDB", &clock).is_some());

    clock.advance_hours(25);
    assert!(fc.is_blocked("uid1", "IGDB", &clock).is_none()); // 24h expired
    assert!(fc.is_blocked("uid1", "Steam", &clock).is_some()); // 7d still active

    clock.advance_days(7);
    assert!(fc.is_blocked("uid1", "Steam", &clock).is_none()); // 7d expired

    // Success cache 30d TTL
    let mut map = HashMap::new();
    let m = MediaResult {
        title: "Game One".into(),
        cached_at: "2026-12-01T00:00:00.000Z".into(),
        ..Default::default()
    };
    map.insert("uid1".into(), m);
    save_media_cache(&paths.cache_file, &map).unwrap();

    let clock_29d = FakeClock::new(parse_iso_utc_ms("2026-12-30T00:00:00.000Z").unwrap());
    assert_eq!(load_media_cache(&paths.cache_file, &clock_29d).len(), 1);
    let clock_31d = FakeClock::new(parse_iso_utc_ms("2027-01-01T00:00:00.000Z").unwrap());
    assert_eq!(load_media_cache(&paths.cache_file, &clock_31d).len(), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn skips_missing_keys_and_enforces_igdb_rate_limit_and_backoff() {
    let dir = test_dir("igdb-rate");
    let _ = fs::remove_dir_all(&dir);
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = MockTransport::default();

    // Missing keys -> skips Proxy, IGDB, SGDB quietly and hits Local fallback
    let sleep_noop = |ms: i64| clock.advance_ms(ms);
    let mut resolver = MediaResolver::load(
        paths.clone(),
        MediaCredentials::default(),
        &clock,
        &transport,
        &sleep_noop,
    );
    let res = resolver.resolve("FS_1", "Game One", None);
    assert_eq!(res.source, "Local");
    let log = fs::read_to_string(&paths.log_file).unwrap();
    assert!(log.contains("skipped: missing key"));

    // IGDB with 429 backoff + 4 req/s spacing (250ms)
    transport.push_post(
        "oauth2/token",
        200,
        r#"{"access_token":"tok","expires_in":3600}"#,
    );
    transport.push_post("api.igdb.com/v4/games", 429, "");
    transport.push_post(
        "api.igdb.com/v4/games",
        200,
        r#"[{"id":7,"name":"Game Two","cover":{"image_id":"c1"}}]"#,
    );

    resolver.on_credentials_changed(MediaCredentials {
        igdb_client_id: "id".into(),
        igdb_client_secret: "sec".into(),
        ..Default::default()
    });
    let res2 = resolver.resolve("FS_2", "Game Two", None);
    assert_eq!(res2.igdb_game_id, "7");
    let ts = &resolver.igdb_state.request_timestamps_ms;
    assert!(ts.len() >= 2);
    assert!(ts[1] - ts[0] >= 250);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn required_title_cases_and_title_sanity() {
    // 1. TLauncher extracts "Minecraft" from parentheses
    let tl_candidates = NameCandidateGenerator::generate(Some("TLauncher (Minecraft)"), 6);
    assert!(tl_candidates
        .iter()
        .any(|c| c.name.eq_ignore_ascii_case("Minecraft")));

    // 2. Yharnam Together resolves "Bloodborne" via override/mocked lookup
    let dir = test_dir("yharnam");
    let _ = fs::remove_dir_all(&dir);
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let transport = MockTransport::default();
    transport.push_get(
        "storesearch",
        200,
        r#"{"items":[{"id":999999,"name":"Bloodborne"}]}"#,
    );
    transport.push_get("appdetails", 200, r#"{"999999":{"success":true,"data":{"name":"Bloodborne","short_description":"Action RPG"}}}"#);
    let sleep_noop = |_: i64| {};
    let mut resolver = MediaResolver::load(
        paths,
        MediaCredentials::default(),
        &clock,
        &transport,
        &sleep_noop,
    );
    let mut ov = HashMap::new();
    ov.insert(
        "FS_yharnam".into(),
        OverrideEntry {
            app_id: String::new(),
            display_name: "Bloodborne".into(),
            igdb_game_id: String::new(),
            steam_grid_db_game_id: String::new(),
        },
    );
    resolver.overrides = ov;
    let res = resolver.resolve("FS_yharnam", "Yharnam Together", None);
    assert_eq!(res.title, "Bloodborne");
    assert_eq!(res.source, "Steam");

    // 3. TitleSanity rejects version-hex and GUID titles
    assert!(!TitleSanity::is_sane_name(Some("version-a1b2c3d4e5")));
    assert!(!TitleSanity::is_sane_name(Some(
        "3f2504e0-4f89-11d3-9a0c-0305e82c3301"
    )));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn igdb_selects_best_score_joins_genres_escapes_backslash_and_refreshes_401() {
    use radial_core::naming::NameCandidateGenerator;
    use radial_media::sources::igdb::{resolve_igdb, IgdbClientState};
    use radial_media::sources::SourceOutcome;

    let clock = FakeClock::new(1_700_000_000_000);
    let transport = MockTransport::default();
    transport.push_post(
        "oauth2/token",
        200,
        r#"{"access_token":"tok1","expires_in":3600}"#,
    );
    transport.push_post("v4/games", 401, r#"{"message":"expired"}"#);
    transport.push_post(
        "oauth2/token",
        200,
        r#"{"access_token":"tok2","expires_in":3600}"#,
    );
    transport.push_post(
        "v4/games",
        200,
        r#"[
            {"id":1,"name":"Game One Deluxe","genres":[{"name":"Action"}]},
            {"id":2,"name":"Game One","genres":[{"name":"Action"},{"name":"RPG"}]}
        ]"#,
    );

    let creds = MediaCredentials {
        igdb_client_id: "cid".into(),
        igdb_client_secret: "sec".into(),
        ..Default::default()
    };
    let mut state = IgdbClientState::default();
    let candidates = NameCandidateGenerator::generate(Some(r"Game\One"), 3);
    let sleep_noop = |_: i64| {};
    let outcome = resolve_igdb(
        r"Game\One",
        None,
        &candidates,
        &creds,
        &mut state,
        &clock,
        &sleep_noop,
        &transport,
    );
    match outcome {
        SourceOutcome::Found(media) => {
            assert_eq!(media.igdb_game_id, "2");
            assert_eq!(media.genre, "Action, RPG");
        }
        other => panic!("expected Found, got {other:?}"),
    }
    let calls = transport.calls.lock().unwrap();
    assert_eq!(
        calls.iter().filter(|u| u.contains("oauth2/token")).count(),
        2
    );
    assert_eq!(
        radial_media::sources::igdb::escape_igdb_query(r#"Game\One "Two""#),
        r#"Game\\One \"Two\""#
    );
}
