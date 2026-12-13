//! Deterministic artwork invalidation race tests at the
//! production fail-lock boundary (see artwork_failcache).

use super::*;

/// Deterministic race at the REAL lock boundary: production
/// fail-lock hooks report Attempted/Acquired/Released from
/// `lock_artwork_config` itself. The writer is paused inside
/// its protected section (write hook); the invalidator is
/// observed reaching Attempted yet provably not Acquired while
/// the writer holds the lock (absence guaranteed by the held
/// lock; a lock-free implementation would acquire at once);
/// after release, the invalidator's Acquired must follow the
/// writer's Released, and no stale record may survive.
fn run_write_vs_invalidation_race(suffix: &str, single_game: bool) {
    // Both hooks are process-global: serialize race tests.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let dir = std::env::temp_dir().join(format!(
        "radiallauncher-artwork-race-{suffix}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gamea.jpg"), b"positive").unwrap();
    type Event = (String, FailLockEvent);
    let (event_tx, event_rx) = std::sync::mpsc::channel::<Event>();
    set_fail_lock_hook_for_test(Some(std::sync::Arc::new(move |event| {
        let _ = event_tx.send((format!("{:?}", std::thread::current().id()), event));
    })));
    // Writer pause via channels (not a barrier): if this test
    // panics while the writer is paused holding the lock, the
    // drop guard below releases it during unwind so no other
    // test can cascade-hang on the leaked lock holder.
    let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let release_rx = std::sync::Arc::new(std::sync::Mutex::new(release_rx));
    let hook_dir = dir.clone();
    set_fail_write_hook_for_test(Some(std::sync::Arc::new(move |target: &Path| {
        // Pause ONLY this test's writes: the hook is global, and
        // parallel tests' guarded writes must neither block nor
        // steal the entered signal.
        if target == hook_dir {
            let _ = entered_tx.send(());
            let _ = release_rx.lock().unwrap().recv();
        }
    })));
    struct WriterRelease(Option<std::sync::mpsc::Sender<()>>);
    impl Drop for WriterRelease {
        fn drop(&mut self) {
            if let Some(tx) = self.0.take() {
                let _ = tx.send(());
            }
        }
    }
    let release_guard = WriterRelease(Some(release_tx));
    let mut events: Vec<Event> = Vec::new();
    let drain_until = |events: &mut Vec<Event>, done: &dyn Fn(&[Event]) -> bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !done(events) {
            match event_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok(event) => events.push(event),
                Err(_) => assert!(
                    std::time::Instant::now() < deadline,
                    "timed out waiting for lock events: {events:?}"
                ),
            }
        }
    };
    // Writer: revision check passes, then pauses inside the
    // protected section holding the real lock. Thread ids are
    // captured from the threads THEMSELVES (never inferred from
    // event order — parallel tests also acquire this lock).
    let start_revision = artwork_config_revision();
    let (writer_id_tx, writer_id_rx) = std::sync::mpsc::channel::<String>();
    let writer_dir = dir.clone();
    let writer = std::thread::spawn(move || {
        let _ = writer_id_tx.send(format!("{:?}", std::thread::current().id()));
        // Re-capture on rejection: parallel tests bump the
        // process-wide generation; production requests capture a
        // fresh snapshot the same way. The successful attempt is
        // the one that pauses in the write hook (check passed).
        for _ in 0..200 {
            let (_, revision) = capture_credentials_snapshot();
            if write_fail_record_guarded(&writer_dir, "gamea", true, revision) {
                return true;
            }
            std::thread::yield_now();
        }
        false
    });
    let writer_tid = writer_id_rx.recv().unwrap();
    entered_rx
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("writer must reach the paused guarded write");
    drain_until(&mut events, &|ev| {
        ev.iter()
            .any(|(tid, e)| tid == &writer_tid && *e == FailLockEvent::Acquired)
    });
    // Invalidator reaches the production lock helper while the
    // writer still holds the lock.
    let (invalidator_id_tx, invalidator_id_rx) = std::sync::mpsc::channel::<String>();
    let invalidator_dir = dir.clone();
    let invalidator = std::thread::spawn(move || {
        let _ = invalidator_id_tx.send(format!("{:?}", std::thread::current().id()));
        if single_game {
            clear_artwork_fail_record(&invalidator_dir, "gamea");
        } else {
            clear_artwork_fail_records(&invalidator_dir);
        }
    });
    let invalidator_tid = invalidator_id_rx.recv().unwrap();
    drain_until(&mut events, &|ev| {
        ev.iter()
            .any(|(tid, e)| tid == &invalidator_tid && *e == FailLockEvent::Attempted)
    });
    // Bounded absence window: Acquired is impossible until the
    // writer releases; without the lock it would fire at once.
    let window_end = std::time::Instant::now() + std::time::Duration::from_millis(300);
    while std::time::Instant::now() < window_end {
        match event_rx.recv_timeout(window_end - std::time::Instant::now()) {
            Ok(event) => events.push(event),
            Err(_) => break,
        }
    }
    assert!(
        !events
            .iter()
            .any(|(tid, e)| tid == &invalidator_tid && *e == FailLockEvent::Acquired),
        "invalidator entered protected section while writer held lock: {events:?}"
    );
    // Release writer; it writes + releases, then the
    // invalidator acquires, bumps generation, deletes the record.
    drop(release_guard);
    let written = writer.join().unwrap();
    invalidator.join().unwrap();
    // Both threads finished: every hook event was already sent
    // (send happens-before thread exit), so drain non-blocking.
    while let Ok(event) = event_rx.try_recv() {
        events.push(event);
    }
    set_fail_write_hook_for_test(None);
    set_fail_lock_hook_for_test(None);
    let index_of = |tid: &str, event: FailLockEvent| {
        events
            .iter()
            .position(|(t, e)| t == tid && *e == event)
            .unwrap_or_else(|| panic!("missing {event:?} for {tid} in {events:?}"))
    };
    assert!(
        index_of(&invalidator_tid, FailLockEvent::Acquired)
            > index_of(&writer_tid, FailLockEvent::Released),
        "invalidator acquired only after writer released: {events:?}"
    );
    assert!(written, "guarded write under captured revision completes");
    assert!(
        read_fail_record(&dir, "gamea").is_none(),
        "no stale negative record may survive the invalidation"
    );
    assert!(dir.join("gamea.jpg").exists(), "positive cache preserved");
    let fresh_revision = artwork_config_revision();
    assert_ne!(fresh_revision, start_revision);
    let mut written_fresh = false;
    let mut attempt_revision = fresh_revision;
    for _ in 0..200 {
        if write_fail_record_guarded(&dir, "gamea", true, attempt_revision) {
            written_fresh = true;
            break;
        }
        attempt_revision = artwork_config_revision();
        std::thread::yield_now();
    }
    assert!(written_fresh);
    assert!(read_fail_record(&dir, "gamea").is_some());
    assert!(dir.join("gamea.jpg").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn stale_write_cannot_survive_concurrent_full_invalidation() {
    run_write_vs_invalidation_race("full", false);
}

#[test]
fn stale_write_cannot_survive_concurrent_single_game_invalidation() {
    run_write_vs_invalidation_race("single", true);
}
