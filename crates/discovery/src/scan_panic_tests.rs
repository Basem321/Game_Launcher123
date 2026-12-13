use super::*;
use crate::worker_manager::DiscoveryWorkerManager;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::sync::Arc;

fn panic_test_game(name: &str, source: &str, unique_id: &str) -> DetectedGame {
    let exe = format!(r"C:\Games\{unique_id}\game.exe");
    let dir = format!(r"C:\Games\{unique_id}");
    serde_json::from_value(serde_json::json!({
        "Name": name, "Source": source, "UniqueId": unique_id,
        "LaunchTarget": exe, "ExePath": exe, "InstallDir": dir,
        "LaunchArgs": "", "SteamAppId": ""
    }))
    .unwrap()
}

fn run_scan(
    manager: &DiscoveryWorkerManager,
    providers: Vec<Box<dyn GameProvider + Send>>,
    cached: &[DetectedGame],
    timeout_ms: u64,
) -> (Vec<DetectedGame>, Vec<String>) {
    discover_with_timeouts_managed(
        manager,
        providers,
        cached,
        Duration::from_millis(timeout_ms),
        &AtomicBool::new(false),
    )
}

fn has_diag(diags: &[String], needle: &str) -> bool {
    diags.iter().any(|d| d.contains(needle))
}

#[derive(Default)]
struct PanicShared {
    calls: AtomicUsize,
    current: AtomicUsize,
    max_current: AtomicUsize,
}

/// First execution panics; later executions succeed. Tracks entry
/// concurrency so tests can prove the provider never ran on two
/// workers at once.
struct PanickingProvider {
    shared: Arc<PanicShared>,
}

impl GameProvider for PanickingProvider {
    fn name(&self) -> &'static str {
        "PanickingTest"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        let now = self.shared.current.fetch_add(1, AtomicOrdering::SeqCst) + 1;
        self.shared
            .max_current
            .fetch_max(now, AtomicOrdering::SeqCst);
        let call = self.shared.calls.fetch_add(1, AtomicOrdering::SeqCst);
        if call == 0 {
            self.shared.current.fetch_sub(1, AtomicOrdering::SeqCst);
            panic!("deliberate test panic in provider");
        }
        std::thread::sleep(Duration::from_millis(30));
        self.shared.current.fetch_sub(1, AtomicOrdering::SeqCst);
        vec![panic_test_game(
            "Recovered Game",
            "PanickingTest",
            "panic_1",
        )]
    }
}

struct HealthyProvider;
impl GameProvider for HealthyProvider {
    fn name(&self) -> &'static str {
        "HealthyTest"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        std::thread::sleep(Duration::from_millis(5));
        vec![panic_test_game("Healthy Game", "HealthyTest", "healthy_1")]
    }
}

struct StuckProvider;
impl GameProvider for StuckProvider {
    fn name(&self) -> &'static str {
        "StuckTest"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        std::thread::sleep(Duration::from_millis(2000));
        vec![panic_test_game("Stuck Game", "StuckTest", "stuck_1")]
    }
}

fn panicking(shared: &Arc<PanicShared>) -> Box<dyn GameProvider + Send> {
    Box::new(PanickingProvider {
        shared: Arc::clone(shared),
    })
}

fn panic_cached() -> Vec<DetectedGame> {
    vec![panic_test_game(
        "Cached Panic Game",
        "PanickingTest",
        "panic_cached",
    )]
}

#[test]
fn provider_panic_recovers_with_single_replacement_worker() {
    let manager = DiscoveryWorkerManager::new();
    let shared = Arc::new(PanicShared::default());
    let cached = panic_cached();

    // Scan 1: one worker, panic diagnosed, slot not left busy,
    // cached games preserved.
    let (games, diags) = run_scan(&manager, vec![panicking(&shared)], &cached, 5000);
    assert!(
        has_diag(&diags, "PanickingTest") && has_diag(&diags, "result=panic"),
        "{diags:?}"
    );
    assert!(
        games.iter().any(|g| g.unique_id == "panic_cached"),
        "{games:?}"
    );
    assert_eq!(manager.spawned_count(), 1);
    assert_eq!(shared.calls.load(AtomicOrdering::SeqCst), 1);

    // Next eligible scans replace the retired worker exactly once
    // (a dispatch in the brief Retiring window reports busy).
    let mut recovered = false;
    for _ in 0..200 {
        let (games, diags) = run_scan(&manager, vec![panicking(&shared)], &cached, 2000);
        if has_diag(&diags, "result=ok") {
            assert!(games.iter().any(|g| g.unique_id == "panic_1"), "{games:?}");
            recovered = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(recovered, "provider must recover after panic");
    assert_eq!(manager.spawned_count(), 2, "exactly one replacement");
    assert!(shared.max_current.load(AtomicOrdering::SeqCst) <= 1);

    // Replacement is reused; no extra workers on later scans.
    let (games, diags) = run_scan(&manager, vec![panicking(&shared)], &cached, 2000);
    assert!(has_diag(&diags, "result=ok"), "{diags:?}");
    assert!(games.iter().any(|g| g.unique_id == "panic_1"));
    assert_eq!(manager.spawned_count(), 2);

    // Shutdown rejects new work without spawning or executing.
    let calls_before = shared.calls.load(AtomicOrdering::SeqCst);
    manager.shutdown();
    assert!(manager.is_shutdown());
    let (games, diags) = run_scan(&manager, vec![panicking(&shared)], &cached, 50);
    assert!(has_diag(&diags, "result=shutdown"), "{diags:?}");
    assert!(games.iter().any(|g| g.unique_id == "panic_cached"));
    assert_eq!(manager.spawned_count(), 2);
    assert_eq!(shared.calls.load(AtomicOrdering::SeqCst), calls_before);
}

#[test]
fn provider_panic_is_isolated_from_healthy_providers() {
    let manager = DiscoveryWorkerManager::new();
    let shared = Arc::new(PanicShared::default());
    let (games, diags) = run_scan(
        &manager,
        vec![panicking(&shared), Box::new(HealthyProvider)],
        &panic_cached(),
        5000,
    );
    assert!(
        games.iter().any(|g| g.unique_id == "healthy_1"),
        "{games:?}"
    );
    assert!(
        games.iter().any(|g| g.unique_id == "panic_cached"),
        "{games:?}"
    );
    assert!(has_diag(&diags, "result=panic"), "{diags:?}");
    assert!(
        has_diag(&diags, "HealthyTest") && has_diag(&diags, "result=ok"),
        "{diags:?}"
    );
}

#[test]
fn concurrent_dispatch_after_panic_spawns_one_replacement() {
    let manager = Arc::new(DiscoveryWorkerManager::new());
    let shared = Arc::new(PanicShared::default());
    let (_games, diags) = run_scan(&manager, vec![panicking(&shared)], &panic_cached(), 5000);
    assert!(has_diag(&diags, "result=panic"), "{diags:?}");
    assert_eq!(manager.spawned_count(), 1);

    // Hammer dispatch from several threads: however they race the
    // Retiring -> Dead transition, only one replacement spawns.
    let started = Arc::new(AtomicUsize::new(0));
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let manager = Arc::clone(&manager);
            let shared = Arc::clone(&shared);
            let started = Arc::clone(&started);
            std::thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(5);
                while Instant::now() < deadline {
                    match manager.dispatch(panicking(&shared)) {
                        crate::worker_manager::Dispatch::Started(req) => {
                            started.fetch_add(1, AtomicOrdering::SeqCst);
                            let _ = req.rx.recv();
                            return;
                        }
                        _ => std::thread::sleep(Duration::from_millis(1)),
                    }
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    assert!(started.load(AtomicOrdering::SeqCst) >= 1);
    assert_eq!(manager.spawned_count(), 2, "exactly one replacement");
    assert!(shared.max_current.load(AtomicOrdering::SeqCst) <= 1);
}

#[test]
fn shutdown_does_not_block_on_stuck_provider() {
    let manager = DiscoveryWorkerManager::new();
    let cached = vec![panic_test_game("Stuck Game", "StuckTest", "stuck_1")];
    let (_games, diags) = run_scan(&manager, vec![Box::new(StuckProvider)], &cached, 50);
    assert!(has_diag(&diags, "result=timeout"), "{diags:?}");
    assert_eq!(manager.spawned_count(), 1);

    let started = Instant::now();
    manager.shutdown();
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "shutdown must not join a stuck worker"
    );

    let (games, diags) = run_scan(&manager, vec![Box::new(StuckProvider)], &cached, 50);
    assert!(games.iter().any(|g| g.unique_id == "stuck_1"));
    assert!(has_diag(&diags, "result=shutdown"), "{diags:?}");
    assert_eq!(manager.spawned_count(), 1);
}
