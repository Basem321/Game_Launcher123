use super::*;
use crate::worker_manager::DiscoveryWorkerManager;
use std::fs;
use std::path::PathBuf;

struct SlowProvider;
impl GameProvider for SlowProvider {
    fn name(&self) -> &'static str {
        "SlowTest"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        std::thread::sleep(Duration::from_millis(300));
        vec![]
    }
}

fn test_game(name: &str, source: &str, unique_id: &str) -> DetectedGame {
    // Distinct exe/install paths per identity: dedup merges on
    // targeting fields, so shared paths would collapse fixtures.
    let exe = format!(r"C:\Games\{unique_id}\game.exe");
    let dir = format!(r"C:\Games\{unique_id}");
    serde_json::from_value(serde_json::json!({
        "Name": name,
        "Source": source,
        "UniqueId": unique_id,
        "LaunchTarget": exe,
        "ExePath": exe,
        "InstallDir": dir,
        "LaunchArgs": "",
        "SteamAppId": ""
    }))
    .unwrap()
}

macro_rules! sleep_provider {
    ($type_name:ident, $provider_name:expr, $sleep_ms:expr, $games:expr) => {
        struct $type_name;
        impl GameProvider for $type_name {
            fn name(&self) -> &'static str {
                $provider_name
            }
            fn discover(&self) -> Vec<DetectedGame> {
                std::thread::sleep(Duration::from_millis($sleep_ms));
                $games()
            }
        }
    };
}

sleep_provider!(StubbornProvider, "Stubborn", 600, || vec![test_game(
    "Stubborn Game",
    "Stubborn",
    "s_1"
)]);
sleep_provider!(PatientProviderA, "PatientA", 500, || vec![test_game(
    "Alpha", "PatientA", "a_1"
)]);
sleep_provider!(PatientProviderB, "PatientB", 500, || vec![test_game(
    "Beta", "PatientB", "b_1"
)]);
sleep_provider!(GlacialProvider, "Glacial", 2000, || vec![test_game(
    "Glacial Game",
    "Glacial",
    "g_1"
)]);
sleep_provider!(InstantProvider, "Instant", 5, || vec![test_game(
    "Instant Game",
    "Instant",
    "i_1"
)]);
sleep_provider!(DupeProvider, "Dupe", 5, || vec![test_game(
    "Alpha", "Dupe", "a_1"
)]);

#[test]
fn timed_out_provider_preserves_cached_games_and_atomic_cache_round_trips() {
    let cached: Vec<DetectedGame> = vec![serde_json::from_value(serde_json::json!({
        "Name": "Cached Title",
        "Source": "SlowTest",
        "UniqueId": "slow_1",
        "LaunchTarget": r"C:\Games\Slow\game.exe",
        "ExePath": r"C:\Games\Slow\game.exe",
        "InstallDir": r"C:\Games\Slow",
        "LaunchArgs": "",
        "SteamAppId": ""
    }))
    .unwrap()];
    let cancel = AtomicBool::new(false);
    let (games, diags) = discover_with_timeouts(
        vec![Box::new(SlowProvider)],
        &cached,
        Duration::from_millis(40),
        &cancel,
    );
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].unique_id, "slow_1");
    assert!(diags.iter().any(|d| d.contains("SlowTest")));

    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit/scan-service");
    let path = dir.join("library.json");
    save_library_cache_atomic(&path, &games).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    let written: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(written["schema"], 2);
    let generated_at = written["generatedAt"]
        .as_str()
        .expect("generatedAt written");
    assert!(
        generated_at.contains('T'),
        "generatedAt must be ISO-8601: {generated_at}"
    );
    let reloaded = load_library_cache(&path);
    assert_eq!(reloaded.len(), 1);
    assert_eq!(reloaded[0].unique_id, "slow_1");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn providers_run_concurrently_not_serially() {
    // Two 500ms providers: serial execution would take >=1000ms.
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    let (games, diags) = discover_with_timeouts_managed(
        &DiscoveryWorkerManager::new(),
        vec![Box::new(PatientProviderA), Box::new(PatientProviderB)],
        &[],
        Duration::from_secs(5),
        &cancel,
    );
    let elapsed = started.elapsed();
    assert_eq!(games.len(), 2);
    assert!(
        elapsed < Duration::from_millis(850),
        "providers must overlap in time, took {elapsed:?}"
    );
    assert!(diags.iter().any(|d| d.contains("PatientA")
        && d.contains("result=ok")
        && d.contains("games=1")
        && d.contains("duration_ms=")));
    assert!(diags
        .iter()
        .any(|d| d.contains("PatientB") && d.contains("result=ok")));
}

#[test]
fn timed_out_provider_preserves_cache_and_others_still_return() {
    let cached = vec![test_game("Glacial Game", "Glacial", "g_1")];
    let cancel = AtomicBool::new(false);
    let (games, diags) = discover_with_timeouts_managed(
        &DiscoveryWorkerManager::new(),
        vec![Box::new(GlacialProvider), Box::new(InstantProvider)],
        &cached,
        Duration::from_millis(80),
        &cancel,
    );
    // Fast provider's game arrives; slow provider's CACHED game is
    // preserved instead of being wiped by the timeout.
    assert!(
        games.iter().any(|g| g.unique_id == "i_1"),
        "fast provider result kept: {games:?}"
    );
    assert!(
        games.iter().any(|g| g.unique_id == "g_1"),
        "cached game preserved: {games:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.contains("Glacial") && d.contains("result=timeout")),
        "{diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| d.contains("Instant") && d.contains("result=ok")),
        "{diags:?}"
    );
}

#[test]
fn preset_cancel_preserves_cache_and_never_starts_providers() {
    let cached = vec![test_game("Alpha", "PatientA", "a_1")];
    let cancel = AtomicBool::new(true);
    let (games, diags) = discover_with_timeouts_managed(
        &DiscoveryWorkerManager::new(),
        vec![Box::new(PatientProviderA), Box::new(InstantProvider)],
        &cached,
        Duration::from_secs(5),
        &cancel,
    );
    assert!(
        games.iter().any(|g| g.unique_id == "a_1"),
        "cached games survive cancellation"
    );
    assert!(
        diags.iter().any(|d| d.contains("result=cancelled")),
        "{diags:?}"
    );
}

#[test]
fn concurrent_scan_still_deduplicates() {
    let cancel = AtomicBool::new(false);
    let (games, _diags) = discover_with_timeouts_managed(
        &DiscoveryWorkerManager::new(),
        vec![Box::new(PatientProviderA), Box::new(DupeProvider)],
        &[],
        Duration::from_secs(5),
        &cancel,
    );
    assert_eq!(
        games.len(),
        1,
        "same identity from two sources dedupes to one: {games:?}"
    );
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
