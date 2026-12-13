//! Deterministic transaction-overlap tests: blocking inside the
//! mutate closure holds the first transaction after load, before
//! save, under the path lock; channels signal the overlap (no
//! sleeps). Without whole-sequence locking the second save would
//! discard the first update and these assertions would fail.

use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

fn tx_test_dir() -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../artifacts/test-data/rust-unit/failure-cache-tx-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct TxClock(i64);
impl Clock for TxClock {
    fn now_unix_ms(&self) -> i64 {
        self.0
    }
}

fn seed_file(dir: &Path, entries: serde_json::Value) -> PathBuf {
    let path = dir.join("cache_failures.json");
    let seed = serde_json::json!({ "schema": 2, "entries": entries });
    fs::write(&path, serde_json::to_string_pretty(&seed).unwrap()).unwrap();
    path
}

/// Run transaction A (held inside its mutation) overlapping
/// transaction B (attempted while A is held), then release A.
fn hold_first_transaction_overlap<A, B>(path: &Path, first: A, second: B)
where
    A: FnOnce(&mut MediaFailureCache) + Send + 'static,
    B: FnOnce(&mut MediaFailureCache) + Send + 'static,
{
    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (attempt_tx, attempt_rx) = mpsc::channel::<()>();
    let path_a = path.to_path_buf();
    let thread_a = std::thread::spawn(move || {
        MediaFailureCache::update_transaction(&path_a, |cache| {
            first(cache);
            let _ = entered_tx.send(());
            let _ = release_rx.recv();
            Ok(())
        })
        .unwrap();
    });
    entered_rx.recv().unwrap();

    let path_b = path.to_path_buf();
    let thread_b = std::thread::spawn(move || {
        let _ = attempt_tx.send(());
        MediaFailureCache::update_transaction(&path_b, |cache| {
            second(cache);
            Ok(())
        })
        .unwrap();
    });
    attempt_rx.recv().unwrap();

    let _ = release_tx.send(());
    thread_a.join().unwrap();
    thread_b.join().unwrap();
}

#[test]
fn held_record_then_migration_both_updates_survive() {
    let dir = tx_test_dir();
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let path = seed_file(
        &dir,
        serde_json::json!({
            "steam_570|gameidentitygate": {"kind": "NotAGame", "at": iso(86_400_000)},
            "steam_570|steam": {"kind": "NotFound", "at": iso(3_600_000)}
        }),
    );

    // A (resolver failure record) is held after load, before save;
    // B (legacy migration + its own record) attempts meanwhile.
    hold_first_transaction_overlap(
        &path,
        move |cache| {
            cache.record("game_a", "IGDB", MediaFailureKind::Network, &TxClock(now));
        },
        move |cache| {
            cache.remove_identity_gate_entries();
            cache.record("game_b", "Steam", MediaFailureKind::NotFound, &TxClock(now));
        },
    );

    let cache = MediaFailureCache::load(&path);
    let fixed = TxClock(now);
    assert!(
        cache
            .is_blocked("steam_570", "GameIdentityGate", &fixed)
            .is_none(),
        "migration removed only the gate entry"
    );
    assert_eq!(
        cache
            .is_blocked("steam_570", "Steam", &fixed)
            .map(|(k, _)| k),
        Some(MediaFailureKind::NotFound),
        "unrelated pre-existing entry preserved"
    );
    assert!(
        cache.is_blocked("game_a", "IGDB", &fixed).is_some(),
        "held transaction's record survived the second writer"
    );
    assert!(
        cache.is_blocked("game_b", "Steam", &fixed).is_some(),
        "second transaction read latest state and its record survived"
    );
    assert_eq!(cache.len(), 3);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn held_record_then_clear_for_game_preserves_unrelated() {
    let dir = tx_test_dir();
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let path = seed_file(
        &dir,
        serde_json::json!({
            "game_one|steam": {"kind": "NotFound", "at": iso(3_600_000)},
            "game_two|igdb": {"kind": "Network", "at": iso(3_600_000)}
        }),
    );

    hold_first_transaction_overlap(
        &path,
        move |cache| {
            cache.record(
                "game_three",
                "Steam",
                MediaFailureKind::Network,
                &TxClock(now),
            );
        },
        move |cache| {
            cache.clear_for_game("game_one");
        },
    );

    let cache = MediaFailureCache::load(&path);
    let fixed = TxClock(now);
    assert!(cache.is_blocked("game_one", "Steam", &fixed).is_none());
    assert!(
        cache.is_blocked("game_two", "IGDB", &fixed).is_some(),
        "clear must not erase another game's entry"
    );
    assert!(
        cache.is_blocked("game_three", "Steam", &fixed).is_some(),
        "concurrent record survives the clear"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn held_record_then_resolver_record_both_survive() {
    let dir = tx_test_dir();
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let path = seed_file(
        &dir,
        serde_json::json!({
            "seed_game|steam": {"kind": "NotFound", "at": iso(3_600_000)}
        }),
    );

    hold_first_transaction_overlap(
        &path,
        move |cache| {
            cache.record(
                "game_one",
                "Steam",
                MediaFailureKind::Network,
                &TxClock(now),
            );
        },
        move |cache| {
            cache.record(
                "game_two",
                "Wikipedia",
                MediaFailureKind::RateLimited,
                &TxClock(now),
            );
        },
    );

    let cache = MediaFailureCache::load(&path);
    let fixed = TxClock(now);
    assert!(cache.is_blocked("game_one", "Steam", &fixed).is_some());
    assert!(cache.is_blocked("game_two", "Wikipedia", &fixed).is_some());
    assert!(cache.is_blocked("seed_game", "Steam", &fixed).is_some());
    assert_eq!(cache.len(), 3);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bom_transaction_round_trip_persists_and_preserves() {
    let dir = tx_test_dir();
    let path = dir.join("cache_failures.json");
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let seed = serde_json::json!({
        "schema": 2,
        "entries": {
            "steam_570|gameidentitygate": {"kind": "NotAGame", "at": iso(86_400_000)},
            "steam_570|steam": {"kind": "NotFound", "at": iso(3_600_000)},
            "manual_1|igdb": {"kind": "Network", "at": iso(3_600_000)}
        }
    });
    let mut bommed = vec![0xEF, 0xBB, 0xBF];
    bommed.extend_from_slice(serde_json::to_string_pretty(&seed).unwrap().as_bytes());
    fs::write(&path, &bommed).unwrap();

    // Real transaction against the BOM-prefixed file on disk.
    MediaFailureCache::update_transaction(&path, |cache| {
        cache.remove_identity_gate_entries();
        cache.record(
            "new_game",
            "Steam",
            MediaFailureKind::Network,
            &TxClock(now),
        );
        Ok(())
    })
    .unwrap();

    // Reload from disk: modification persisted, unrelated valid
    // records preserved, and the rewritten file is plain JSON.
    let raw = fs::read(&path).unwrap();
    assert!(
        !raw.starts_with(&[0xEF, 0xBB, 0xBF]),
        "save rewrites without BOM"
    );
    let cache = MediaFailureCache::load(&path);
    let fixed = TxClock(now);
    assert_eq!(cache.len(), 3, "2 preserved - gate + 1 new record");
    assert!(cache.is_blocked("steam_570", "Steam", &fixed).is_some());
    assert!(cache.is_blocked("manual_1", "IGDB", &fixed).is_some());
    assert!(cache.is_blocked("new_game", "Steam", &fixed).is_some());
    assert!(cache
        .is_blocked("steam_570", "GameIdentityGate", &fixed)
        .is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_file_transaction_recovers_to_valid_file() {
    // Documented recovery: an unparseable cache loads as empty and
    // the transaction overwrites it with a valid file containing
    // the new record. The corrupt original is NOT preserved (no
    // backup is written by design), and its unparseable contents
    // are never claimed as recoverable.
    let dir = tx_test_dir();
    let path = dir.join("cache_failures.json");
    fs::write(&path, "{ this is not json").unwrap();
    let now = crate::time::SystemClock.now_unix_ms();

    MediaFailureCache::update_transaction(&path, |cache| {
        cache.record(
            "game_one",
            "Steam",
            MediaFailureKind::Network,
            &TxClock(now),
        );
        Ok(())
    })
    .unwrap();

    let raw = fs::read_to_string(&path).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed["schema"], FAILURE_CACHE_SCHEMA);
    let cache = MediaFailureCache::load(&path);
    assert_eq!(cache.len(), 1);
    assert!(cache
        .is_blocked("game_one", "Steam", &TxClock(now))
        .is_some());
    let _ = fs::remove_dir_all(&dir);
}
