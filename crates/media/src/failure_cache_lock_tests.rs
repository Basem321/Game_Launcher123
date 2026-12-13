//! Transaction lock-boundary proofs (FIX 4): production-path
//! hooks fire at Attempted/Acquired/Loaded/Saved so ordering is
//! proven at the actual lock, not at pre-call announcements.

use super::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;

fn lock_test_dir() -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../artifacts/test-data/rust-unit/failure-cache-lock-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

struct LockClock(i64);
impl Clock for LockClock {
    fn now_unix_ms(&self) -> i64 {
        self.0
    }
}

fn lock_seed_file(dir: &Path, entries: serde_json::Value) -> PathBuf {
    let path = dir.join("cache_failures.json");
    let seed = serde_json::json!({ "schema": 2, "entries": entries });
    fs::write(&path, serde_json::to_string_pretty(&seed).unwrap()).unwrap();
    path
}

/// FIX 4 proof at the actual lock boundary: production-path
/// hooks fire Attempted (pre-lock), Acquired, Loaded, Saved
/// (post-save, still locked). While A is held inside its
/// mutation, B must be observed reaching Attempted yet provably
/// NOT Acquired (absence is guaranteed by the held lock, not by
/// timing); after A commits, B's Acquired must follow A's
/// Saved in the event order. Removing the lock makes B's
/// Acquired fire during the held window and fails this test.
#[test]
fn transaction_lock_ordering_proven_at_production_boundary() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    let dir = lock_test_dir();
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let path = lock_seed_file(
        &dir,
        serde_json::json!({
            "seed|steam": {"kind": "NotFound", "at": iso(3_600_000)}
        }),
    );

    // Global hook: tag every event with the firing thread.
    let (event_tx, event_rx) = mpsc::channel::<(String, TxHookEvent)>();
    set_transaction_hook_for_test(Some(Arc::new(move |event| {
        let _ = event_tx.send((format!("{:?}", std::thread::current().id()), event));
    })));
    let mut events: Vec<(String, TxHookEvent)> = Vec::new();
    let next_event = |events: &mut Vec<(String, TxHookEvent)>| {
        let timeout = Instant::now() + Duration::from_secs(10);
        loop {
            match event_rx.recv_timeout(Duration::from_millis(200)) {
                Ok(event) => {
                    events.push(event);
                    return;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    assert!(Instant::now() < timeout, "timed out waiting for hook event");
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => panic!("hook channel closed"),
            }
        }
    };

    // A: held inside its mutation (lock held) until released.
    let (a_id_tx, a_id_rx) = mpsc::channel::<String>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let path_a = path.clone();
    let thread_a = std::thread::spawn(move || {
        MediaFailureCache::update_transaction(&path_a, |cache| {
            let _ = a_id_tx.send(format!("{:?}", std::thread::current().id()));
            let _ = release_rx.recv();
            cache.record("game_a", "IGDB", MediaFailureKind::Network, &LockClock(now));
            Ok(())
        })
        .unwrap();
    });
    let a_id = a_id_rx.recv().unwrap();

    // B: announces its thread id, then calls the transaction.
    let (b_id_tx, b_id_rx) = mpsc::channel::<String>();
    let path_b = path.clone();
    let thread_b = std::thread::spawn(move || {
        let _ = b_id_tx.send(format!("{:?}", std::thread::current().id()));
        MediaFailureCache::update_transaction(&path_b, |cache| {
            cache.record(
                "game_b",
                "Steam",
                MediaFailureKind::Network,
                &LockClock(now),
            );
            Ok(())
        })
        .unwrap();
    });
    let b_id = b_id_rx.recv().unwrap();

    // Wait until B's Attempted event (actual pre-lock point in
    // production code) has fired.
    while !events
        .iter()
        .any(|(id, e)| *id == b_id && *e == TxHookEvent::Attempted)
    {
        next_event(&mut events);
    }
    // B cannot acquire while A is held: scan events for a
    // bounded window — absence here is guaranteed by the lock,
    // and a lock-free implementation would fire Acquired at once.
    let window_end = Instant::now() + Duration::from_millis(300);
    while Instant::now() < window_end {
        match event_rx.recv_timeout(window_end - Instant::now()) {
            Ok(event) => events.push(event),
            Err(_) => break,
        }
    }
    assert!(
        !events
            .iter()
            .any(|(id, e)| *id == b_id && *e == TxHookEvent::Acquired),
        "B acquired the lock while A held the transaction: {events:?}"
    );

    // Release A; then B must acquire strictly after A's Saved.
    let _ = release_tx.send(());
    while !events
        .iter()
        .any(|(id, e)| *id == b_id && *e == TxHookEvent::Saved)
    {
        next_event(&mut events);
    }
    thread_a.join().unwrap();
    thread_b.join().unwrap();
    set_transaction_hook_for_test(None);

    let index_of = |id: &str, event: TxHookEvent| {
        events
            .iter()
            .position(|(t, e)| t == id && *e == event)
            .unwrap_or_else(|| panic!("missing {event:?} for {id} in {events:?}"))
    };
    assert!(
        index_of(&b_id, TxHookEvent::Acquired) > index_of(&a_id, TxHookEvent::Saved),
        "B entered the protected section only after A committed: {events:?}"
    );
    assert!(index_of(&a_id, TxHookEvent::Loaded) < index_of(&a_id, TxHookEvent::Saved));

    let cache = MediaFailureCache::load(&path);
    let fixed = LockClock(now);
    assert!(cache.is_blocked("game_a", "IGDB", &fixed).is_some());
    assert!(cache.is_blocked("game_b", "Steam", &fixed).is_some());
    assert!(cache.is_blocked("seed", "Steam", &fixed).is_some());
    let _ = fs::remove_dir_all(&dir);
}

/// Different cache paths use different locks: a held transaction
/// on path 1 must not block a transaction on path 2.
#[test]
fn different_paths_do_not_block_each_other() {
    use std::time::Duration;
    let dir = lock_test_dir();
    let now = crate::time::SystemClock.now_unix_ms();
    let iso = |ago_ms: i64| crate::time::format_iso_utc_ms(now - ago_ms);
    let path_one = lock_seed_file(
        &dir,
        serde_json::json!({"one|steam": {"kind": "NotFound", "at": iso(3_600_000)}}),
    );
    let path_two = dir.join("other_cache_failures.json");
    fs::write(
        &path_two,
        serde_json::to_string_pretty(&serde_json::json!({
            "schema": 2,
            "entries": {"two|steam": {"kind": "NotFound", "at": iso(3_600_000)}}
        }))
        .unwrap(),
    )
    .unwrap();

    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let held_path = path_one.clone();
    let held = std::thread::spawn(move || {
        MediaFailureCache::update_transaction(&held_path, |cache| {
            let _ = entered_tx.send(());
            let _ = release_rx.recv();
            cache.record(
                "held_game",
                "Steam",
                MediaFailureKind::Network,
                &LockClock(now),
            );
            Ok(())
        })
        .unwrap();
    });
    entered_rx.recv().unwrap();

    let (done_tx, done_rx) = mpsc::channel::<()>();
    let other_path = path_two.clone();
    let other = std::thread::spawn(move || {
        MediaFailureCache::update_transaction(&other_path, |cache| {
            cache.record(
                "free_game",
                "Steam",
                MediaFailureKind::Network,
                &LockClock(now),
            );
            Ok(())
        })
        .unwrap();
        let _ = done_tx.send(());
    });
    // Bounded liveness wait only: with per-path locks the other
    // transaction completes while the first is still held.
    done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("different path must not block on the held transaction");

    let _ = release_tx.send(());
    held.join().unwrap();
    other.join().unwrap();
    assert!(MediaFailureCache::load(&path_one)
        .is_blocked("held_game", "Steam", &LockClock(now))
        .is_some());
    assert!(MediaFailureCache::load(&path_two)
        .is_blocked("free_game", "Steam", &LockClock(now))
        .is_some());
    let _ = fs::remove_dir_all(&dir);
}
