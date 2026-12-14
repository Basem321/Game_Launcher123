//! Release-mode panic-recovery probe (not a test harness).
//!
//! Built with the workspace Release profile (`panic = "unwind"`,
//! exactly like the shipped launcher), this binary drives the
//! production `DiscoveryWorkerManager`/`discover_with_timeouts_managed`
//! lifecycle with a provider whose first execution panics. It
//! verifies that the process survives, the panic is caught and
//! diagnosed, cached games are preserved, a replacement worker
//! recovers the provider exactly once, executions never overlap,
//! and a healthy provider is unaffected. Exits 0 only if every
//! check passes; prints one `PROBE ...` line per check.

use radial_core::models::DetectedGame;
use radial_discovery::providers::GameProvider;
use radial_discovery::scan_service::discover_with_timeouts_managed;
use radial_discovery::worker_manager::DiscoveryWorkerManager;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn game(name: &str, source: &str, unique_id: &str) -> DetectedGame {
    let exe = format!(r"C:\Games\{unique_id}\game.exe");
    let dir = format!(r"C:\Games\{unique_id}");
    serde_json::from_value(serde_json::json!({
        "Name": name, "Source": source, "UniqueId": unique_id,
        "LaunchTarget": exe, "ExePath": exe, "InstallDir": dir,
        "LaunchArgs": "", "SteamAppId": ""
    }))
    .unwrap()
}

#[derive(Default)]
struct Shared {
    calls: AtomicUsize,
    current: AtomicUsize,
    max_current: AtomicUsize,
}

struct PanickingProvider {
    shared: Arc<Shared>,
}

impl GameProvider for PanickingProvider {
    fn name(&self) -> &'static str {
        "ProbePanic"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        let now = self.shared.current.fetch_add(1, Ordering::SeqCst) + 1;
        self.shared.max_current.fetch_max(now, Ordering::SeqCst);
        let call = self.shared.calls.fetch_add(1, Ordering::SeqCst);
        if call == 0 {
            self.shared.current.fetch_sub(1, Ordering::SeqCst);
            panic!("probe deliberate provider panic");
        }
        std::thread::sleep(Duration::from_millis(20));
        self.shared.current.fetch_sub(1, Ordering::SeqCst);
        vec![game("Recovered", "ProbePanic", "probe_1")]
    }
}

struct HealthyProvider;
impl GameProvider for HealthyProvider {
    fn name(&self) -> &'static str {
        "ProbeHealthy"
    }
    fn discover(&self) -> Vec<DetectedGame> {
        vec![game("Healthy", "ProbeHealthy", "probe_healthy")]
    }
}

fn panicking(shared: &Arc<Shared>) -> Box<dyn GameProvider + Send> {
    Box::new(PanickingProvider {
        shared: Arc::clone(shared),
    })
}

fn has(diags: &[String], needle: &str) -> bool {
    diags.iter().any(|d| d.contains(needle))
}

fn main() {
    let mut failures = 0;
    let mut check = |label: &str, ok: bool, detail: String| {
        println!(
            "PROBE {label} {} {detail}",
            if ok { "PASS" } else { "FAIL" }
        );
        if !ok {
            failures += 1;
        }
    };

    let manager = DiscoveryWorkerManager::new();
    let shared = Arc::new(Shared::default());
    let cached = vec![game("Cached", "ProbePanic", "probe_cached")];
    let cancel = AtomicBool::new(false);

    // Scan 1: panic must be caught (process alive), diagnosed,
    // cache preserved, exactly one worker spawned.
    let (games, diags) = discover_with_timeouts_managed(
        &manager,
        vec![panicking(&shared), Box::new(HealthyProvider)],
        &cached,
        Duration::from_secs(5),
        &cancel,
    );
    check("process_survives_panic", true, "still running".into());
    check(
        "panic_diagnosed",
        has(&diags, "ProbePanic") && has(&diags, "result=panic"),
        format!("{diags:?}"),
    );
    check(
        "cached_preserved",
        games.iter().any(|g| g.unique_id == "probe_cached"),
        format!("games={}", games.len()),
    );
    check(
        "healthy_isolated",
        games.iter().any(|g| g.unique_id == "probe_healthy") && has(&diags, "result=ok"),
        format!("games={}", games.len()),
    );
    check(
        "one_worker_per_provider",
        manager.spawned_count() == 2,
        format!("spawned={}", manager.spawned_count()),
    );

    // Scan 2+: replacement worker recovers the provider.
    let mut recovered = false;
    for _ in 0..100 {
        let (games, diags) = discover_with_timeouts_managed(
            &manager,
            vec![panicking(&shared)],
            &cached,
            Duration::from_secs(2),
            &cancel,
        );
        if has(&diags, "result=ok") && games.iter().any(|g| g.unique_id == "probe_1") {
            recovered = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    check(
        "replacement_recovers",
        recovered,
        format!("calls={}", shared.calls.load(Ordering::SeqCst)),
    );
    // 2 initial workers + exactly 1 replacement for the panicked
    // provider = 3 total; the healthy worker is never replaced.
    check(
        "exactly_one_replacement",
        manager.spawned_count() == 3,
        format!("spawned={}", manager.spawned_count()),
    );
    check(
        "no_concurrent_execution",
        shared.max_current.load(Ordering::SeqCst) <= 1,
        format!("max_current={}", shared.max_current.load(Ordering::SeqCst)),
    );

    manager.shutdown();
    println!(
        "PROBE overall {}",
        if failures == 0 { "PASS" } else { "FAIL" }
    );
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
