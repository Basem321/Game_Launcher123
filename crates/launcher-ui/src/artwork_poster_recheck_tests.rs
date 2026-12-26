//! Offline tests for weak-poster rechecking, bounded backoff retries and
//! Recovered sidecars kept only until a verified image replaces them.

use super::test_support::*;
use super::*;
use crate::artwork_commands::{cache, thumb};
use crate::artwork_poster_builders::build_tier6_poster;
use crate::artwork_queue::RetryKind;
use std::cell::Cell;
use std::collections::HashMap;

fn cdn(app: &str, file: &str) -> String {
    format!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{app}/{file}")
}

fn seed_recovered(dir: &std::path::Path, stem: &str, match_key: &str, url: &str) -> String {
    let (orig, _) = cache::store_original(dir, stem, &banner_bytes()).unwrap();
    let fname = orig.file_name().unwrap().to_str().unwrap().to_owned();
    let json = serde_json::json!({
        "version": 3, "matchKey": match_key, "originalFile": fname, "provider": "Recovered",
        "sourceUrl": url, "artworkType": "landscape", "manual": false,
        "width": 460, "height": 215, "fetchedAtUnix": 1700000000
    });
    std::fs::write(dir.join(format!("{stem}.json")), json.to_string()).unwrap();
    thumb::ensure_card_thumbnail(dir, stem, &orig);
    fname
}

#[test]
fn tier6_written_while_fetches_fail_becomes_tier5_or_4_without_portrait() {
    let dir = test_dir("weak6");
    let m = media();
    for (stem, app) in [("b5", "610"), ("b4", "611")] {
        let mk = format!("steam:{app}");
        let req = own_request(&dir, stem, &mk, &m, app);
        let mut fail = fetch_from(HashMap::new());
        let t6 = resolve_poster(&req, &mut fail).unwrap();
        assert_eq!(t6.tier, 6, "outage produces tier 6 first");

        let mut map = HashMap::new();
        let expected = if stem == "b5" {
            map.insert(cdn(app, "header.jpg"), banner_bytes());
            5u8
        } else {
            map.insert(
                cdn(app, "library_hero.jpg"),
                textured(1000, 500, [70, 40, 90]),
            );
            map.insert(cdn(app, "logo.png"), logo_bytes());
            4u8
        };
        let mut req_up = own_request(&dir, stem, &mk, &m, app);
        req_up.upgrade = true;
        let upgraded = resolve_poster(&req_up, &mut fetch_from(map)).unwrap();
        assert_eq!(
            upgraded.tier, expected,
            "recheck must try tiers better than 6 (4/5), not stop after 2/3"
        );
        assert_ne!(upgraded.provider, "Designed", "replaced by real source art");
        thumb_rgba(&upgraded.path);
        let s = cache::read_sidecar(&dir, stem).unwrap();
        assert_eq!(s.tier, expected);
        assert!(
            !s.source_url.is_empty(),
            "verified replacement has recorded source URL"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn offline_or_failed_recheck_keeps_old_poster_untouched() {
    let dir = test_dir("keep-old");
    let m = media();
    let app = "620";
    let mut map = HashMap::new();
    map.insert(cdn(app, "header.jpg"), banner_bytes());
    let req = own_request(&dir, "keep", "steam:620", &m, app);
    let t5 = resolve_poster(&req, &mut fetch_from(map)).unwrap();
    assert_eq!(t5.tier, 5);
    let orig_before = cache::read_sidecar(&dir, "keep").unwrap().original_file;

    let mut req_up = own_request(&dir, "keep", "steam:620", &m, app);
    req_up.upgrade = true;
    let off = resolve_poster(&req_up, &mut fetch_from(HashMap::new())).unwrap();
    assert_eq!(off.tier, 5);
    assert_eq!(off.path, t5.path);
    assert_eq!(
        cache::read_sidecar(&dir, "keep").unwrap().original_file,
        orig_before
    );

    let mut net_fail = |_url: &str| Err(RetryKind::Network);
    let net = resolve_poster(&req_up, &mut net_fail).unwrap();
    assert_eq!(net.tier, 5);
    assert_eq!(
        cache::read_sidecar(&dir, "keep").unwrap().original_file,
        orig_before
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saved_tier6_is_rechecked_once_and_failed_entries_respect_backoff() {
    let dir = test_dir("saved6");
    let m = media();
    // Legacy tier 6 written by an older version: no retry record on disk.
    build_tier6_poster(&dir, "legacy6", "steam:630", None, [225, 29, 72], "").unwrap();
    let req = own_request(&dir, "legacy6", "steam:630", &m, "630");
    let mut m630 = HashMap::new();
    m630.insert(cdn("630", "header.jpg"), banner_bytes());
    let res = resolve_poster(&req, &mut fetch_from(m630.clone())).unwrap();
    assert_eq!(
        res.tier, 5,
        "previously saved posters get a recheck even without upgrade flag"
    );

    // New tier 6 written during fetch failures: records retry state and backs off.
    let req2 = own_request(&dir, "new6", "steam:631", &m, "631");
    let mut fail = |_url: &str| Err(RetryKind::Network);
    assert_eq!(resolve_poster(&req2, &mut fail).unwrap().tier, 6);
    let retry_raw =
        std::fs::read_to_string(dir.join("new6.poster-retry.json")).expect("retry state recorded");
    let rv: serde_json::Value = serde_json::from_str(&retry_raw).unwrap();
    assert_eq!(rv.get("fetchFailed").and_then(|v| v.as_bool()), Some(true));
    assert!(
        rv.get("nextRetryAtMs")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            > 0
    );

    // Non-upgrade call during backoff serves cached tier 6 with zero network fetches.
    let calls = Cell::new(0);
    let mut counting = |url: &str| {
        calls.set(calls.get() + 1);
        if url.ends_with("header.jpg") {
            Ok(banner_bytes())
        } else {
            Err(RetryKind::NotFound)
        }
    };
    let cached = resolve_poster(&req2, &mut counting).unwrap();
    assert_eq!(cached.tier, 6);
    assert_eq!(
        calls.get(),
        0,
        "bounded retries with existing backoff: no hammering in backoff window"
    );

    // Explicit recheck is not blocked by backoff and replaces only on success.
    let mut m631 = HashMap::new();
    m631.insert(cdn("631", "header.jpg"), banner_bytes());
    let mut req_up = own_request(&dir, "new6", "steam:631", &m, "631");
    req_up.upgrade = true;
    let up = resolve_poster(&req_up, &mut fetch_from(m631)).unwrap();
    assert_eq!(up.tier, 5);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tier5_recheck_upgrades_to_tier4_and_full_recheck_marker_rechecks_all_tiers() {
    let dir = test_dir("t5up");
    let m = media();
    let mut map5 = HashMap::new();
    map5.insert(cdn("640", "header.jpg"), banner_bytes());
    let req5 = own_request(&dir, "g5", "steam:640", &m, "640");
    assert_eq!(
        resolve_poster(&req5, &mut fetch_from(map5)).unwrap().tier,
        5
    );

    let mut map4 = HashMap::new();
    map4.insert(
        cdn("640", "library_hero.jpg"),
        textured(1000, 500, [70, 40, 90]),
    );
    map4.insert(cdn("640", "logo.png"), logo_bytes());
    let mut req5_up = own_request(&dir, "g5", "steam:640", &m, "640");
    req5_up.upgrade = true;
    assert_eq!(
        resolve_poster(&req5_up, &mut fetch_from(map4))
            .unwrap()
            .tier,
        4,
        "tier 5 can become tier 4"
    );

    // Rescan marker forces full tier recheck even when upgrade flag is false.
    std::fs::write(
        dir.join("g5.poster-retry.json"),
        r#"{"forceFullRecheck":true}"#,
    )
    .unwrap();
    let mut own_p = media();
    own_p.cover_url = "https://images.igdb.com/igdb/image/upload/t_cover_big/p.jpg".into();
    let mut pmap = HashMap::new();
    pmap.insert(
        "https://images.igdb.com/igdb/image/upload/t_cover_big_2x/p.jpg".to_owned(),
        portrait_bytes(),
    );
    pmap.insert(
        "https://images.igdb.com/igdb/image/upload/t_cover_big/p.jpg".to_owned(),
        portrait_bytes(),
    );
    let req_full = own_request(&dir, "g5", "steam:640", &own_p, "640");
    let full = resolve_poster(&req_full, &mut fetch_from(pmap)).unwrap();
    assert_eq!(
        full.tier, 2,
        "full recheck finds tier 2 portrait even from cached built poster"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recovered_sidecars_keep_showing_until_verified_image_replaces_them() {
    let dir = test_dir("recovered");
    // Case A: Recovered sidecar with invented CDN header URL (landscape).
    let orig_a = seed_recovered(&dir, "recA", "steam:650", &cdn("650", "header.jpg"));
    let m = media();
    let mut req_off = own_request(&dir, "recA", "steam:650", &m, "650");
    // Never deleted before replacement, and never silently accepted as trusted tier 5.
    let offline = resolve_poster(&req_off, &mut |_u: &str| Err(RetryKind::Network)).unwrap();
    assert!(std::path::Path::new(&offline.path).is_file());
    assert_eq!(
        cache::read_sidecar(&dir, "recA")
            .map(|s| s.provider)
            .as_deref(),
        Some("Recovered"),
        "old Recovered sidecar stays until a verified replacement exists"
    );
    req_off.upgrade = true;
    let fetch_calls = Cell::new(0);
    let mut failing_count = |_u: &str| {
        fetch_calls.set(fetch_calls.get() + 1);
        Err(RetryKind::Network)
    };
    let still_old = resolve_poster(&req_off, &mut failing_count).unwrap();
    assert!(fetch_calls.get() > 0, "Recovered entries are rechecked");
    assert_eq!(
        still_old.provider, "Recovered",
        "failed recheck keeps showing Recovered art, not tier 6"
    );
    assert_eq!(
        cache::read_sidecar(&dir, "recA").unwrap().original_file,
        orig_a
    );

    // Replacement with verified tier 5 banner replaces Recovered atomically.
    let mut rmap = HashMap::new();
    rmap.insert(cdn("650", "header.jpg"), banner_bytes());
    let replaced = resolve_poster(&req_off, &mut fetch_from(rmap)).unwrap();
    assert_ne!(replaced.provider, "Recovered");
    assert_eq!(replaced.tier, 5);

    // Case B: non-Steam Recovered sidecar (unprovenanced by strict rule) is never purged/invalidated early.
    let orig_b = seed_recovered(&dir, "recB", "name:legacy mod", "");
    crate::artwork_provenance::purge_unprovenanced_sidecars(&dir);
    assert!(
        dir.join("recB.json").exists(),
        "startup purge must not delete Recovered art early"
    );
    let req_b = own_request(&dir, "recB", "name:legacy mod", &m, "");
    let mut req_b_up = req_b;
    req_b_up.upgrade = true;
    let kept = resolve_poster(&req_b_up, &mut |_u: &str| Err(RetryKind::Network)).unwrap();
    assert_eq!(kept.provider, "Recovered");
    assert_eq!(
        cache::read_sidecar(&dir, "recB").unwrap().original_file,
        orig_b
    );
    assert!(thumb::decode_bounded(&std::fs::read(kept.path).unwrap()).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}
