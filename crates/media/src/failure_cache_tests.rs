use super::*;
use std::fs;
use std::path::PathBuf;

fn test_dir() -> PathBuf {
    // Unique per call: tests in this file run in parallel and must
    // never share (and clobber) one fixture directory.
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../artifacts/test-data/rust-unit/failure-cache-migration-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct FixedClock(i64);
impl Clock for FixedClock {
    fn now_unix_ms(&self) -> i64 {
        self.0
    }
}

#[test]
fn legacy_identity_gate_migration_preserves_media_failures() {
    let dir = test_dir();
    let path = dir.join("cache_failures.json");
    // Realistic legacy file: an old GameIdentityGate verdict for a
    // valid game, plus unrelated per-provider media failures.
    // Timestamps are generated relative to the real clock so the
    // save-prune TTLs (24h retryable / 7d NotFound) don't eat the
    // "preserved" entries while this test runs on any date.
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let legacy = serde_json::json!({
        "schema": 2,
        "entries": {
            "steam_570|gameidentitygate": {"kind": "NotAGame", "at": iso(11 * 86_400_000)},
            "reg_valorant|gameidentitygate": {"kind": "NotAGame", "at": iso(7 * 86_400_000)},
            "steam_570|steam": {"kind": "NotFound", "at": iso(3_600_000)},
            "reg_valorant|igdb": {"kind": "Network", "at": iso(3_600_000)},
            "manual_1|steamgriddb": {"kind": "RateLimited", "at": iso(3_600_000)}
        }
    });
    fs::write(&path, serde_json::to_string_pretty(&legacy).unwrap()).unwrap();

    let mut cache = MediaFailureCache::load(&path);
    assert_eq!(cache.len(), 5);
    let clock = FixedClock(crate::time::SystemClock.now_unix_ms());

    let removed = cache.remove_identity_gate_entries();
    assert_eq!(removed, 2, "only the two legacy gate records are dropped");
    assert_eq!(cache.len(), 3);

    // The previously gated games are no longer blocked by anything.
    assert!(cache
        .is_blocked("steam_570", "GameIdentityGate", &clock)
        .is_none());
    assert!(cache
        .is_blocked("reg_valorant", "GameIdentityGate", &clock)
        .is_none());
    // Unrelated media-provider failure behavior is intact.
    assert_eq!(
        cache
            .is_blocked("steam_570", "Steam", &clock)
            .map(|(k, _)| k),
        Some(MediaFailureKind::NotFound)
    );
    assert_eq!(
        cache
            .is_blocked("reg_valorant", "IGDB", &clock)
            .map(|(k, _)| k),
        Some(MediaFailureKind::Network)
    );
    assert_eq!(
        cache
            .is_blocked("manual_1", "SteamGridDB", &clock)
            .map(|(k, _)| k),
        Some(MediaFailureKind::RateLimited)
    );

    // Migration persists and survives a reload; a second run is a no-op.
    cache.save(&path).unwrap();
    let mut reloaded = MediaFailureCache::load(&path);
    assert_eq!(reloaded.len(), 3);
    assert_eq!(reloaded.remove_identity_gate_entries(), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn concurrent_transactions_never_lose_updates() {
    use std::sync::{Arc, Barrier};
    let dir = test_dir();
    let path = dir.join("cache_failures.json");
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let seed = serde_json::json!({
        "schema": 2,
        "entries": {
            "steam_570|gameidentitygate": {"kind": "NotAGame", "at": iso(86_400_000)},
            "steam_570|steam": {"kind": "NotFound", "at": iso(3_600_000)}
        }
    });
    fs::write(&path, serde_json::to_string_pretty(&seed).unwrap()).unwrap();
    let clock_holder = Arc::new(FixedClock(now));

    // A: migration concurrent with a provider failure record.
    // B: two concurrent records for different games.
    // C: clear_for_game concurrent with an unrelated record.
    for _round in 0..3 {
        let barrier = Arc::new(Barrier::new(2));
        let p1 = path.clone();
        let b1 = Arc::clone(&barrier);
        let t1 = std::thread::spawn(move || {
            b1.wait();
            MediaFailureCache::update_transaction(&p1, |cache| {
                cache.remove_identity_gate_entries();
                Ok(())
            })
            .unwrap();
        });
        let p2 = path.clone();
        let b2 = Arc::clone(&barrier);
        let clock2 = Arc::clone(&clock_holder);
        let t2 = std::thread::spawn(move || {
            b2.wait();
            MediaFailureCache::update_transaction(&p2, |cache| {
                cache.record("reg_valorant", "IGDB", MediaFailureKind::Network, &*clock2);
                Ok(())
            })
            .unwrap();
        });
        t1.join().unwrap();
        t2.join().unwrap();
        let mut cache = MediaFailureCache::load(&path);
        assert!(cache
            .is_blocked("steam_570", "GameIdentityGate", &FixedClock(now))
            .is_none());
        assert_eq!(
            cache
                .is_blocked("reg_valorant", "IGDB", &FixedClock(now))
                .map(|(k, _)| k),
            Some(MediaFailureKind::Network),
            "concurrent record must survive migration"
        );
        assert_eq!(
            cache
                .is_blocked("steam_570", "Steam", &FixedClock(now))
                .map(|(k, _)| k),
            Some(MediaFailureKind::NotFound),
            "pre-existing provider entry must survive both transactions"
        );
        // Reset for the next round: re-seed the gate entry.
        cache.record(
            "steam_570",
            "GameIdentityGate",
            MediaFailureKind::NotAGame,
            &FixedClock(now),
        );
        cache.save(&path).unwrap();
    }

    // Two concurrent records for DIFFERENT games: both survive.
    let barrier = Arc::new(Barrier::new(2));
    let transactions: Vec<_> = [("game_one", "Steam"), ("game_two", "Wikipedia")]
        .iter()
        .map(|(uid, src)| {
            let p = path.clone();
            let b = Arc::clone(&barrier);
            let clock = Arc::clone(&clock_holder);
            let (uid, src) = (uid.to_string(), src.to_string());
            std::thread::spawn(move || {
                b.wait();
                MediaFailureCache::update_transaction(&p, |cache| {
                    cache.record(&uid, &src, MediaFailureKind::Network, &*clock);
                    Ok(())
                })
                .unwrap();
            })
        })
        .collect();
    for t in transactions {
        t.join().unwrap();
    }
    let cache = MediaFailureCache::load(&path);
    let fixed = FixedClock(now);
    assert!(cache.is_blocked("game_one", "Steam", &fixed).is_some());
    assert!(cache.is_blocked("game_two", "Wikipedia", &fixed).is_some());

    // Clear-for-one-game concurrent with record-for-another:
    // the unrelated record survives, the cleared game is gone.
    let barrier = Arc::new(Barrier::new(2));
    let p1 = path.clone();
    let b1 = Arc::clone(&barrier);
    let t1 = std::thread::spawn(move || {
        b1.wait();
        MediaFailureCache::update_transaction(&p1, |cache| {
            cache.clear_for_game("game_one");
            Ok(())
        })
        .unwrap();
    });
    let p2 = path.clone();
    let b2 = Arc::clone(&barrier);
    let clock2 = Arc::clone(&clock_holder);
    let t2 = std::thread::spawn(move || {
        b2.wait();
        MediaFailureCache::update_transaction(&p2, |cache| {
            cache.record("game_three", "Steam", MediaFailureKind::NotFound, &*clock2);
            Ok(())
        })
        .unwrap();
    });
    t1.join().unwrap();
    t2.join().unwrap();
    let cache = MediaFailureCache::load(&path);
    assert!(cache.is_blocked("game_one", "Steam", &fixed).is_none());
    assert!(cache.is_blocked("game_three", "Steam", &fixed).is_some());

    // Corrupt file: transaction must not panic and must leave a
    // valid file containing the new record (no partial writes).
    fs::write(&path, "{ this is not json").unwrap();
    MediaFailureCache::update_transaction(&path, |cache| {
        cache.record(
            "game_one",
            "Steam",
            MediaFailureKind::Network,
            &FixedClock(now),
        );
        Ok(())
    })
    .unwrap();
    let cache = MediaFailureCache::load(&path);
    assert!(cache.is_blocked("game_one", "Steam", &fixed).is_some());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bom_prefixed_cache_transactions_preserve_entries() {
    // A BOM-prefixed legacy file still loads (and migrates).
    let dir = test_dir();
    let path = dir.join("cache_failures.json");
    let now = crate::time::SystemClock.now_unix_ms();
    let seed = serde_json::json!({
        "schema": 2,
        "entries": {
            "steam_570|gameidentitygate": {"kind": "NotAGame", "at": crate::time::format_iso_utc_ms(now - 86_400_000)},
            "steam_570|steam": {"kind": "NotFound", "at": crate::time::format_iso_utc_ms(now - 3_600_000)},
            "manual_1|igdb": {"kind": "Network", "at": crate::time::format_iso_utc_ms(now - 3_600_000)}
        }
    });
    let mut bommed = vec![0xEF, 0xBB, 0xBF];
    bommed.extend_from_slice(serde_json::to_string_pretty(&seed).unwrap().as_bytes());
    fs::write(&path, &bommed).unwrap();
    let mut cache = MediaFailureCache::load(&path);
    assert_eq!(cache.len(), 3, "BOM-prefixed file must load fully");
    assert_eq!(cache.remove_identity_gate_entries(), 1);
    assert_eq!(cache.len(), 2, "only the gate entry was removed");
    let _ = fs::remove_dir_all(&dir);
}
