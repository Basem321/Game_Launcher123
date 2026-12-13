//! CancelGuard A -> B registration race regression (see the
//! identity-checked guard in `worker_thread`).

use super::super::worker_thread::set_post_send_hook_for_test;
use crate::providers::GameProvider;
use crate::worker_manager::{DiscoveryWorkerManager, Dispatch, WorkerOutcome};
use radial_core::models::DetectedGame;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Barrier, Mutex};
use std::time::Duration;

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

/// RELIABILITY-A: request A's late CancelGuard cleanup must
/// never erase request B's cancellation registration. The
/// worker is held in a post-send hook (after A's result is
/// delivered, exactly where the old unconditional Drop ran at
/// iteration end); B is dispatched and registers while the
/// worker is held; releasing the hook then runs A's cleanup
/// point. Shutdown must still signal B. Against the old
/// unconditional-Drop implementation B's flag stays false.
#[test]
fn cancel_guard_of_finished_request_cannot_erase_next_handle() {
    struct GuardRaceProvider {
        calls: Arc<AtomicUsize>,
        current: Arc<AtomicUsize>,
        max_current: Arc<AtomicUsize>,
        cancel_seen: Arc<AtomicBool>,
        entered_tx: mpsc::Sender<()>,
        release_rx: Arc<Mutex<mpsc::Receiver<()>>>,
    }
    impl GameProvider for GuardRaceProvider {
        fn name(&self) -> &'static str {
            "GuardRaceTest"
        }
        fn discover(&self) -> Vec<DetectedGame> {
            unreachable!("discover_cancellable is overridden")
        }
        fn discover_cancellable(&self, cancel: &AtomicBool) -> Vec<DetectedGame> {
            let now = self.current.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_current.fetch_max(now, Ordering::SeqCst);
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            if call == 1 {
                let _ = self.entered_tx.send(());
                let _ = self.release_rx.lock().unwrap().recv();
                self.cancel_seen
                    .store(cancel.load(Ordering::Relaxed), Ordering::SeqCst);
            }
            self.current.fetch_sub(1, Ordering::SeqCst);
            vec![shutdown_test_game("guard_1", "GuardRaceTest")]
        }
    }

    let manager = DiscoveryWorkerManager::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let current = Arc::new(AtomicUsize::new(0));
    let max_current = Arc::new(AtomicUsize::new(0));
    let cancel_seen = Arc::new(AtomicBool::new(false));
    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let release_rx = Arc::new(Mutex::new(release_rx));
    let make_provider = || {
        Box::new(GuardRaceProvider {
            calls: Arc::clone(&calls),
            current: Arc::clone(&current),
            max_current: Arc::clone(&max_current),
            cancel_seen: Arc::clone(&cancel_seen),
            entered_tx: entered_tx.clone(),
            release_rx: Arc::clone(&release_rx),
        }) as Box<dyn GameProvider + Send>
    };

    // Hold the worker right after A's result send (the old
    // guard-drop point at iteration end).
    let barrier = Arc::new(Barrier::new(2));
    let hook_barrier = Arc::clone(&barrier);
    set_post_send_hook_for_test(Some(Arc::new(move |name: &str| {
        if name == "GuardRaceTest" {
            hook_barrier.wait();
            hook_barrier.wait();
        }
    })));

    let req_a = match manager.dispatch(make_provider()) {
        Dispatch::Started(s) => s,
        _ => panic!("expected Started for A"),
    };
    let result_a = req_a.rx.recv().expect("A result");
    assert!(matches!(result_a.outcome, WorkerOutcome::Ok(_)));
    barrier.wait(); // A worker is now held in the post-send hook.

    // B registers its handle (dispatch) while A cleanup is held.
    let req_b = match manager.dispatch(make_provider()) {
        Dispatch::Started(s) => s,
        _ => panic!("expected Started for B"),
    };
    assert!(!req_b.cancel.load(Ordering::Relaxed));
    barrier.wait(); // release A's cleanup point
    set_post_send_hook_for_test(None);

    // B executes behind its gate; shutdown must signal B.
    entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("B provider must start");
    manager.shutdown();
    assert!(
        req_b.cancel.load(Ordering::Relaxed),
        "A's old CancelGuard cleanup must not erase B's registration"
    );
    assert_eq!(manager.spawned_count(), 1, "no replacement after shutdown");

    let _ = release_tx.send(());
    let result_b = req_b.rx.recv().expect("B result");
    assert!(matches!(result_b.outcome, WorkerOutcome::Ok(_)));
    assert!(
        cancel_seen.load(Ordering::SeqCst),
        "B observed cancellation"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(max_current.load(Ordering::SeqCst) <= 1, "never concurrent");
}
