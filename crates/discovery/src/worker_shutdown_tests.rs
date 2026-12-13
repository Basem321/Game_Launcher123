//! Deterministic shutdown-lifecycle tests (FIX 2). Ordering is
//! established with barriers/channels and a production-path
//! worker gate hook — never with sleeps.

use super::worker_thread::{set_post_send_hook_for_test, set_recv_gate_hook_for_test};
use super::*;
use crate::providers::GameProvider;
use radial_core::models::DetectedGame;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Barrier, Mutex};
use std::time::{Duration, Instant};

fn shutdown_test_game(unique_id: &str, source: &str) -> DetectedGame {
    let exe = format!(r"C:\Games\{unique_id}\game.exe");
    let dir = format!(r"C:\Games\{unique_id}");
    serde_json::from_value(serde_json::json!({
        "Name": unique_id, "Source": source, "UniqueId": unique_id,
        "LaunchTarget": exe, "ExePath": exe, "InstallDir": dir,
        "LaunchArgs": "", "SteamAppId": ""
    }))
    .unwrap()
}

/// Each test uses a UNIQUE provider name: the recv-gate hook is
/// process-global, so two tests sharing a name would have their
/// workers consume each other's barrier phases and deadlock.
struct GateProvider {
    calls: Arc<AtomicUsize>,
    provider_name: &'static str,
}
impl GameProvider for GateProvider {
    fn name(&self) -> &'static str {
        self.provider_name
    }
    fn discover(&self) -> Vec<DetectedGame> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        vec![shutdown_test_game("gate_1", "GateTest")]
    }
}

/// Test A: shutdown lands between dispatch (publish + cancel
/// registration) and the worker consuming the mailbox. The
/// worker is held at the production recv gate until shutdown
/// has fully returned; the provider must never start.
#[test]
fn shutdown_before_worker_receive_never_starts_provider() {
    let manager = DiscoveryWorkerManager::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let barrier = Arc::new(Barrier::new(2));
    let hook_barrier = Arc::clone(&barrier);
    set_recv_gate_hook_for_test(Some(Arc::new(move |name: &str| {
        if name == "GateShutdownTest" {
            hook_barrier.wait();
            hook_barrier.wait();
        }
    })));

    let started = match manager.dispatch(Box::new(GateProvider {
        calls: Arc::clone(&calls),
        provider_name: "GateShutdownTest",
    })) {
        Dispatch::Started(started) => started,
        _ => panic!("expected Started"),
    };
    // Worker is now held in the gate hook, before any recv. The
    // request is already published with its cancel registered.
    barrier.wait();
    assert!(!started.cancel.load(Ordering::Relaxed));

    manager.shutdown();
    assert!(
        started.cancel.load(Ordering::Relaxed),
        "queued request's registered cancel must be signalled"
    );

    // Release the worker: it must observe shutdown at its start
    // boundary and skip provider execution entirely.
    barrier.wait();
    let result = started.rx.recv().expect("cancelled result delivered");
    set_recv_gate_hook_for_test(None);
    assert!(
        matches!(result.outcome, WorkerOutcome::Cancelled),
        "queued request must be cancelled, not executed"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0, "provider never started");
    assert_eq!(manager.spawned_count(), 1);
}

/// Test B: shutdown while a provider is blocked (simulated
/// uninterruptible call). Shutdown must return without waiting,
/// cancellation must be visible to the running provider, and no
/// replacement worker may spawn.
#[test]
fn shutdown_while_provider_running_cancels_without_blocking() {
    struct BlockingProvider {
        calls: Arc<AtomicUsize>,
        cancel_seen: Arc<AtomicBool>,
        entered_tx: mpsc::Sender<()>,
        release_rx: Arc<Mutex<mpsc::Receiver<()>>>,
    }
    impl GameProvider for BlockingProvider {
        fn name(&self) -> &'static str {
            "BlockingTest"
        }
        fn discover(&self) -> Vec<DetectedGame> {
            unreachable!("discover_cancellable is overridden")
        }
        fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let _ = self.entered_tx.send(());
            let _ = self.release_rx.lock().unwrap().recv();
            self.cancel_seen
                .store(cancel.load(Ordering::Relaxed), Ordering::SeqCst);
            vec![shutdown_test_game("blocking_1", "BlockingTest")]
        }
    }

    let manager = DiscoveryWorkerManager::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let cancel_seen = Arc::new(AtomicBool::new(false));
    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let started = match manager.dispatch(Box::new(BlockingProvider {
        calls: Arc::clone(&calls),
        cancel_seen: Arc::clone(&cancel_seen),
        entered_tx,
        release_rx: Arc::new(Mutex::new(release_rx)),
    })) {
        Dispatch::Started(s) => s,
        _ => panic!("expected Started"),
    };
    entered_rx.recv().unwrap();

    let shutdown_started = Instant::now();
    manager.shutdown();
    assert!(
        shutdown_started.elapsed() < Duration::from_millis(500),
        "shutdown must not join a running/blocked worker"
    );
    assert!(
        started.cancel.load(Ordering::Relaxed),
        "running request cancelled"
    );

    let _ = release_tx.send(());
    let result = started.rx.recv().expect("running provider result");
    assert!(matches!(result.outcome, WorkerOutcome::Ok(_)));
    assert!(
        cancel_seen.load(Ordering::SeqCst),
        "provider observed cancellation"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(manager.spawned_count(), 1, "no replacement after shutdown");
    match manager.dispatch(Box::new(GateProvider {
        calls: Arc::clone(&calls),
        provider_name: "GateTest",
    })) {
        Dispatch::Shutdown => {}
        _ => panic!("dispatch after shutdown must be rejected"),
    }
    assert_eq!(manager.spawned_count(), 1);
}

/// Test C: dispatchers race shutdown. Every accepted request
/// must deliver exactly one result (executed before the flip,
/// or cancelled at the start boundary), no worker may spawn
/// after the flip, and acceptance must stop permanently.
#[test]
fn dispatch_racing_shutdown_loses_no_accepted_work() {
    struct RaceProvider {
        calls: Arc<AtomicUsize>,
    }
    impl GameProvider for RaceProvider {
        fn name(&self) -> &'static str {
            "RaceTest"
        }
        fn discover(&self) -> Vec<DetectedGame> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            vec![shutdown_test_game("race_1", "RaceTest")]
        }
    }

    let manager = Arc::new(DiscoveryWorkerManager::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let started_count = Arc::new(AtomicUsize::new(0));
    let results_count = Arc::new(AtomicUsize::new(0));
    let shutdown_seen = Arc::new(AtomicUsize::new(0));
    let barrier = Arc::new(Barrier::new(5));

    let threads: Vec<_> = (0..4)
        .map(|_| {
            let manager = Arc::clone(&manager);
            let calls = Arc::clone(&calls);
            let started_count = Arc::clone(&started_count);
            let results_count = Arc::clone(&results_count);
            let shutdown_seen = Arc::clone(&shutdown_seen);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                let deadline = Instant::now() + Duration::from_secs(10);
                while Instant::now() < deadline {
                    match manager.dispatch(Box::new(RaceProvider {
                        calls: Arc::clone(&calls),
                    })) {
                        Dispatch::Started(req) => {
                            started_count.fetch_add(1, Ordering::SeqCst);
                            let _ = req.rx.recv();
                            results_count.fetch_add(1, Ordering::SeqCst);
                        }
                        Dispatch::Busy => {}
                        Dispatch::Shutdown => {
                            shutdown_seen.fetch_add(1, Ordering::SeqCst);
                            break;
                        }
                    }
                }
            })
        })
        .collect();
    barrier.wait();
    manager.shutdown();
    for t in threads {
        t.join().unwrap();
    }

    assert_eq!(
        started_count.load(Ordering::SeqCst),
        results_count.load(Ordering::SeqCst),
        "every accepted request delivers exactly one result"
    );
    assert!(
        calls.load(Ordering::SeqCst) <= started_count.load(Ordering::SeqCst),
        "provider executions never exceed accepted requests"
    );
    assert!(
        manager.spawned_count() <= 1,
        "at most the single bounded worker; no replacements"
    );
    assert_eq!(
        shutdown_seen.load(Ordering::SeqCst),
        4,
        "all dispatchers observe shutdown"
    );
    match manager.dispatch(Box::new(RaceProvider { calls })) {
        Dispatch::Shutdown => {}
        _ => panic!("no acceptance after shutdown linearization"),
    }
}

/// Test D: repeated shutdown is safe and idempotent.
#[test]
fn repeated_shutdown_is_idempotent() {
    let manager = DiscoveryWorkerManager::new();
    let calls = Arc::new(AtomicUsize::new(0));
    match manager.dispatch(Box::new(GateProvider {
        calls: Arc::clone(&calls),
        provider_name: "GateRepeatTest",
    })) {
        Dispatch::Started(req) => {
            let _ = req.rx.recv();
        }
        _ => panic!("expected Started"),
    }
    manager.shutdown();
    manager.shutdown();
    manager.shutdown();
    assert!(manager.is_shutdown());
    assert_eq!(manager.spawned_count(), 1);
    match manager.dispatch(Box::new(GateProvider {
        calls,
        provider_name: "GateRepeatTest",
    })) {
        Dispatch::Shutdown => {}
        _ => panic!("expected Shutdown"),
    }
    assert_eq!(manager.spawned_count(), 1);
}

#[cfg(test)]
#[path = "worker_guard_tests.rs"]
mod guard_tests;
