use super::tests::test_game;
use super::*;
use crate::worker_manager::DiscoveryWorkerManager;

struct StubbornProvider;
impl GameProvider for StubbornProvider {
    fn name(&self) -> &'static str {
        "Stubborn"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        std::thread::sleep(Duration::from_millis(600));
        vec![test_game("Stubborn Game", "Stubborn", "s_1")]
    }
}

#[test]
fn worker_lifecycle_bounds_spawn_busy_recovery_and_shutdown() {
    // A non-cooperative provider (ignores its cancel flag and
    // sleeps 600ms) must never accumulate workers across rescans.
    let manager = DiscoveryWorkerManager::new();
    let cached = vec![test_game("Stubborn Game", "Stubborn", "s_1")];
    let cancel = AtomicBool::new(false);

    // Scan 1: times out at 60ms; exactly one worker spawned.
    let (games, diags) = discover_with_timeouts_managed(
        &manager,
        vec![Box::new(StubbornProvider)],
        &cached,
        Duration::from_millis(60),
        &cancel,
    );
    assert!(
        games.iter().any(|g| g.unique_id == "s_1"),
        "cached preserved: {games:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.contains("Stubborn") && d.contains("result=timeout")),
        "{diags:?}"
    );
    assert_eq!(manager.spawned_count(), 1);

    // Scan 2 (immediately): worker still busy -> rejected as busy,
    // NO second thread, cached games still preserved.
    let (games, diags) = discover_with_timeouts_managed(
        &manager,
        vec![Box::new(StubbornProvider)],
        &cached,
        Duration::from_millis(60),
        &cancel,
    );
    assert!(
        games.iter().any(|g| g.unique_id == "s_1"),
        "busy scan preserves cache: {games:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.contains("Stubborn") && d.contains("result=busy")),
        "{diags:?}"
    );
    assert_eq!(
        manager.spawned_count(),
        1,
        "busy provider must not spawn a replacement"
    );

    // Scan 3 after the stuck run finishes (~600ms): the SAME
    // worker recovers and serves the request successfully.
    std::thread::sleep(Duration::from_millis(700));
    let (games, diags) = discover_with_timeouts_managed(
        &manager,
        vec![Box::new(StubbornProvider)],
        &cached,
        Duration::from_secs(5),
        &cancel,
    );
    assert!(
        games.iter().any(|g| g.unique_id == "s_1"),
        "recovered worker returns games: {games:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.contains("Stubborn") && d.contains("result=ok")),
        "{diags:?}"
    );
    assert_eq!(
        manager.spawned_count(),
        1,
        "recovery reuses the same worker"
    );

    // Shutdown: no new work accepted, no new threads spawned.
    manager.shutdown();
    assert!(manager.is_shutdown());
    let (games, diags) = discover_with_timeouts_managed(
        &manager,
        vec![Box::new(StubbornProvider)],
        &cached,
        Duration::from_millis(60),
        &cancel,
    );
    assert!(
        games.iter().any(|g| g.unique_id == "s_1"),
        "shutdown preserves cache: {games:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.contains("Stubborn") && d.contains("result=shutdown")),
        "{diags:?}"
    );
    assert_eq!(manager.spawned_count(), 1);
}
