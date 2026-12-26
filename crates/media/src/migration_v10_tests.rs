//! No-network tests for migration v10 plausibility repair, media_ids cleanup,
//! sticky-ID end-to-end replacement, and preserve_missing_fields protection.

use super::*;
use crate::cache::{load_media_cache_raw, save_media_cache, CURRENT_MATCHER_VERSION};
use crate::models::{HttpResponse, HttpTransport, MediaCredentials};
use crate::online::OnlineMediaConfig;
use crate::resolver::MediaResolver;
use crate::steam_queue::SteamRequestQueue;
use crate::time::{format_iso_utc_ms, Clock, FakeClock};
use crate::worker_client::CircuitBreaker;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("radial-mig10-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn plausible_previous_requires_title_or_matching_steam_appid() {
    let prev = MediaResult {
        title: "Fart Together Demo".into(),
        app_id: "5208630".into(),
        source: "Steam".into(),
        ..Default::default()
    };
    assert!(is_plausible_previous(
        "Fart Together Demo",
        Some("5208630"),
        &prev
    ));
    assert!(is_plausible_previous("Other Title", Some("5208630"), &prev));
    let wrong = MediaResult {
        title: "Mouth".into(),
        app_id: "111".into(),
        igdb_game_id: "222".into(),
        steam_grid_db_game_id: "333".into(),
        source: "IGDB".into(),
        ..Default::default()
    };
    assert!(!is_plausible_previous(
        "Mouth washing",
        Some("2475490"),
        &wrong
    ));
    assert!(!is_plausible_previous("Mouth washing", None, &wrong));
}

#[test]
fn migration_v10_preserves_manual_override_and_good_lv8_and_cleans_wrong() {
    let dir = temp_dir("v10-preserve");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let now = format_iso_utc_ms(clock.now_unix_ms());
    let mk = |title: &str, lv: i32| MediaResult {
        title: title.into(),
        source: "Steam".into(),
        app_id: if title.contains("Fart") {
            "5208630".into()
        } else {
            String::new()
        },
        poster_url: format!("https://cdn.example/{title}.jpg"),
        cached_at: now.clone(),
        lookup_version: lv,
        ..Default::default()
    };
    let mut map = std::collections::HashMap::new();
    map.insert("Manual_mine".into(), mk("Manual Custom Title", 7));
    map.insert("FS_overridden".into(), mk("Chosen Title", 7));
    map.insert("FS_good game".into(), mk("Good Game", 8));
    map.insert("Steam_5208630".into(), mk("Fart Together Demo", 8));
    map.insert("FS_mouth washing".into(), mk("Mouth", 8));
    map.insert("LNK_radial launcher".into(), mk("Radial", 8));
    save_media_cache(&paths.cache_file, &map).unwrap();
    let overrides_raw = r#"{"FS_overridden":{"AppId":"49520","DisplayName":"Chosen Title"}}"#;
    fs::write(&paths.overrides_file, overrides_raw).unwrap();

    let mut ids = ResolvedIds::load(&paths.resolved_ids_file);
    ids.set_igdb("Manual_mine", "1");
    ids.set_igdb("FS_overridden", "2");
    ids.set_igdb("FS_good game", "3");
    ids.set_igdb("FS_mouth washing", "4");
    ids.set_sgdb("FS_mouth washing", "44");
    ids.save(&paths.resolved_ids_file).unwrap();

    let report = migrate_matcher_caches_once(&paths);
    assert!(report.ran);
    assert_eq!(
        report.dropped_media_cache, 2,
        "wrong Mouth + own-launcher dropped"
    );
    assert_eq!(
        report.dropped_resolved_ids, 1,
        "stored ID entry for Mouth key dropped"
    );
    let raw_after = load_media_cache_raw(&paths.cache_file);
    for key in [
        "Manual_mine",
        "FS_overridden",
        "FS_good game",
        "Steam_5208630",
    ] {
        assert!(raw_after.contains_key(key), "{key} must survive");
        assert_eq!(
            serde_json::to_string(&raw_after[key]).unwrap(),
            serde_json::to_string(&map[key]).unwrap(),
            "{key} entry byte-identical"
        );
    }
    assert!(!raw_after.contains_key("FS_mouth washing"));
    assert!(!raw_after.contains_key("LNK_radial launcher"));
    assert_eq!(
        fs::read_to_string(&paths.overrides_file).unwrap(),
        overrides_raw
    );

    let ids_after = ResolvedIds::load(&paths.resolved_ids_file);
    assert_eq!(ids_after.get("Manual_mine").unwrap().igdb_game_id, "1");
    assert_eq!(ids_after.get("FS_overridden").unwrap().igdb_game_id, "2");
    assert_eq!(ids_after.get("FS_good game").unwrap().igdb_game_id, "3");
    assert!(ids_after.get("FS_mouth washing").is_none());
    assert_eq!(read_matcher_version(&dir), MIGRATION_VERSION);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wrong_previous_entry_does_not_overwrite_mouth_washing_via_preserve() {
    let dir = temp_dir("neg-preserve");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let mut map = std::collections::HashMap::new();
    map.insert(
        "FS_mouth washing".into(),
        MediaResult {
            title: "Yawning Animal".into(),
            source: "Steam".into(),
            app_id: "111111".into(),
            poster_url: "https://cdn.steamgriddb.com/wrong-animal.png".into(),
            description: "Wrong animal description".into(),
            cached_at: format_iso_utc_ms(clock.now_unix_ms()),
            lookup_version: CURRENT_MATCHER_VERSION - 1,
            ..Default::default()
        },
    );
    save_media_cache(&paths.cache_file, &map).unwrap();
    let http = |url: &str| -> HttpResponse {
        let _ = url;
        HttpResponse {
            status: 404,
            body: r#"{"schema":1,"error":"not_found"}"#.into(),
            retry_after_secs: None,
        }
    };
    let transport = ClosureHttp(http);
    let mut resolver = MediaResolver::load(
        paths.clone(),
        MediaCredentials::default(),
        &clock,
        &transport,
        &|_| {},
    )
    .with_steam_queue(SteamRequestQueue::new());
    let res = resolver.resolve("FS_mouth washing", "Mouth washing", None);
    assert_ne!(
        res.poster_url,
        "https://cdn.steamgriddb.com/wrong-animal.png"
    );
    assert_ne!(res.description, "Wrong animal description");
    let _ = fs::remove_dir_all(&dir);
}

struct ClosureHttp<F: Fn(&str) -> HttpResponse + Send + Sync>(F);
impl<F: Fn(&str) -> HttpResponse + Send + Sync> HttpTransport for ClosureHttp<F> {
    fn get(&self, url: &str, _headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        Ok((self.0)(url))
    }
    fn post(
        &self,
        _url: &str,
        _headers: &[(&str, &str)],
        _body: &str,
    ) -> Result<HttpResponse, String> {
        Ok(HttpResponse {
            status: 404,
            body: String::new(),
            retry_after_secs: None,
        })
    }
}

#[test]
fn media_ids_json_replaced_with_verified_ids_and_manual_kept() {
    let dir = temp_dir("e2e-sticky-ids");
    let paths = MediaPaths::from_dir(dir.clone());
    let clock = FakeClock::new(1_700_000_000_000);
    let mut ids = ResolvedIds::load(&paths.resolved_ids_file);
    ids.set_igdb("FS_mouth washing", "111");
    ids.set_sgdb("FS_mouth washing", "88888");
    ids.save(&paths.resolved_ids_file).unwrap();

    let transport = ClosureHttp(|url: &str| {
        let body = if url.contains("/v1/game/111") {
            r#"{"schema":1,"id":"111","name":"Mouth","cover":{"imageId":"wrong"}}"#.to_owned()
        } else if url.contains("title=Mouth%20washing") {
            return HttpResponse {
                status: 404,
                body: r#"{"schema":1,"error":"not_found"}"#.into(),
                retry_after_secs: None,
            };
        } else if url.contains("/v1/match?title=Mouthwashing") {
            r#"{"schema":1,"candidates":[{"id":"999","name":"Mouthwashing","score":1}]}"#.to_owned()
        } else if url.contains("/v1/game/999") {
            r#"{"schema":1,"id":"999","name":"Mouthwashing","cover":{"imageId":"cover999"}}"#
                .to_owned()
        } else if url.contains("/v1/sgdb/match?title=Mouthwashing") {
            r#"{"schema":1,"gameId":"5426126","name":"Mouthwashing"}"#.to_owned()
        } else if url.ends_with("/v1/sgdb/art/5426126") {
            r#"{"schema":1,"gameId":"5426126","heroes":[],"grids":[{"url":"https://cdn.steamgriddb.com/grid/mw.png","width":600,"height":900,"score":0,"style":"official"}],"logos":[]}"#.to_owned()
        } else if url.contains("/v1/game/555") {
            r#"{"schema":1,"id":"555","name":"Manual Override Title","cover":{"imageId":"m555"}}"#
                .to_owned()
        } else if url.ends_with("/v1/sgdb/art/666") {
            r#"{"schema":1,"gameId":"666","heroes":[],"grids":[{"url":"https://cdn.steamgriddb.com/grid/man.png","width":600,"height":900,"score":0,"style":"official"}],"logos":[]}"#.to_owned()
        } else {
            return HttpResponse {
                status: 404,
                body: r#"{"schema":1,"error":"not_found"}"#.into(),
                retry_after_secs: None,
            };
        };
        HttpResponse {
            status: 200,
            body,
            retry_after_secs: None,
        }
    });
    fs::write(
        &paths.overrides_file,
        r#"{"Manual_game9":{"AppId":"","DisplayName":"","IgdbGameId":"555","SteamGridDbGameId":"666"}}"#,
    )
    .unwrap();
    let mut ids2 = ResolvedIds::load(&paths.resolved_ids_file);
    ids2.set_igdb("Manual_game9", "555");
    ids2.set_sgdb("Manual_game9", "666");
    ids2.save(&paths.resolved_ids_file).unwrap();

    let online = OnlineMediaConfig {
        enabled: true,
        worker_url: "https://media.example".into(),
        install_id: "install-1234".into(),
    };
    let mut resolver = MediaResolver::load(
        paths.clone(),
        MediaCredentials::default(),
        &clock,
        &transport,
        &|_| {},
    )
    .with_online(online, CircuitBreaker::new())
    .with_steam_queue(SteamRequestQueue::new());

    let res = resolver.resolve("FS_mouth washing", "Mouth washing", Some("2475490"));
    assert_eq!(res.igdb_game_id, "999");
    assert_eq!(res.steam_grid_db_game_id, "5426126");
    let saved = ResolvedIds::load(&paths.resolved_ids_file);
    let entry = saved.get("FS_mouth washing").expect("stored ids entry");
    assert_eq!(entry.igdb_game_id, "999");
    assert_eq!(entry.steam_grid_db_game_id, "5426126");

    let manual = resolver.resolve("Manual_game9", "Original Name", None);
    assert_eq!(manual.igdb_game_id, "555");
    assert_eq!(manual.steam_grid_db_game_id, "666");
    let _ = fs::remove_dir_all(&dir);
}
