//! Discovery scan service matching the established rescan semantics:
//! per-provider timeouts, cancellation, merging cached games on provider failure,
//! and atomic `library.json` v2 cache persistence.

use crate::dedup;
use crate::evidence::paths_have_game_evidence;
use crate::providers::GameProvider;
use radial_core::models::DetectedGame;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn cached_game_verified(game: &DetectedGame) -> bool {
    let source = game.source.to_ascii_lowercase();
    if source != "registry" && source != "folderscan" {
        return true;
    }
    paths_have_game_evidence(Path::new(&game.install_dir), Path::new(&game.exe_path))
}

pub fn merge_preserving_failed_provider_games(
    fresh_batches: Vec<Vec<DetectedGame>>,
    failed_sources: &HashSet<String>,
    previous_cached: &[DetectedGame],
) -> (Vec<DetectedGame>, Vec<String>) {
    let mut all_batches = fresh_batches;
    if !failed_sources.is_empty() {
        // BUG-070: source matching is case-insensitive (a legacy cache
        // entry with source "steam" must survive provider "Steam").
        let failed_lower: HashSet<String> = failed_sources
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        let preserved: Vec<DetectedGame> = previous_cached
            .iter()
            .filter(|game| {
                failed_lower.contains(&game.source.to_ascii_lowercase())
                    && cached_game_verified(game)
            })
            .cloned()
            .collect();
        if !preserved.is_empty() {
            all_batches.push(preserved);
        }
    }
    dedup::merge_and_dedup_with_diagnostics(&all_batches)
}

/// Run every provider through the bounded persistent worker
/// manager (see `worker_manager`): at most one worker thread per
/// provider exists for the process lifetime, however often scans
/// repeat. Each dispatch carries its own deadline and cooperative
/// cancellation flag; a timed-out or busy provider is marked
/// failed, its cached games are preserved by the merge step, and
/// no replacement thread is ever spawned for it. A provider that
/// panics is reported as `result=panic`, its worker is retired,
/// and the next scan spawns one replacement. A structured
/// timing line is emitted per provider (`provider <name>
/// duration_ms=<n> games=<n>
/// result=ok|timeout|cancelled|busy|shutdown|panic|empty-preserved`).
pub fn discover_with_timeouts_managed(
    manager: &crate::worker_manager::DiscoveryWorkerManager,
    providers: Vec<Box<dyn GameProvider + Send>>,
    previous_cached: &[DetectedGame],
    per_provider_timeout: Duration,
    cancel: &AtomicBool,
) -> (Vec<DetectedGame>, Vec<String>) {
    use crate::worker_manager::Dispatch;

    struct Pending {
        deadline: Instant,
        cancel_flag: std::sync::Arc<AtomicBool>,
        started: Instant,
        generation: u64,
        rx: mpsc::Receiver<crate::worker_manager::ProviderResult>,
    }

    let mut diagnostics = Vec::new();
    let mut failed_sources = HashSet::new();
    // Results land by provider index so batch order (provider
    // priority for dedup) is preserved despite completion order.
    let names: Vec<String> = providers.iter().map(|p| p.name().to_owned()).collect();
    let mut slots: Vec<Option<Vec<DetectedGame>>> = providers.iter().map(|_| None).collect();
    let mut pending: std::collections::HashMap<usize, Pending> = Default::default();

    for (index, provider) in providers.into_iter().enumerate() {
        let name = &names[index];
        if cancel.load(Ordering::Relaxed) {
            failed_sources.insert(name.clone());
            diagnostics.push(format!(
                "provider {name} duration_ms=0 games=0 result=cancelled"
            ));
            continue;
        }
        match manager.dispatch(provider) {
            Dispatch::Started(started) => {
                pending.insert(
                    index,
                    Pending {
                        deadline: started.started + per_provider_timeout,
                        cancel_flag: started.cancel,
                        started: started.started,
                        generation: started.generation,
                        rx: started.rx,
                    },
                );
            }
            Dispatch::Busy => {
                failed_sources.insert(name.clone());
                diagnostics.push(format!("provider {name} duration_ms=0 games=0 result=busy"));
            }
            Dispatch::Shutdown => {
                failed_sources.insert(name.clone());
                diagnostics.push(format!(
                    "provider {name} duration_ms=0 games=0 result=shutdown"
                ));
            }
        }
    }

    while !pending.is_empty() {
        if cancel.load(Ordering::Relaxed) {
            for (index, p) in pending.drain() {
                p.cancel_flag.store(true, Ordering::Relaxed);
                let name = &names[index];
                failed_sources.insert(name.clone());
                diagnostics.push(format!(
                    "provider {name} duration_ms={} games=0 result=cancelled",
                    p.started.elapsed().as_millis()
                ));
            }
            break;
        }
        let mut progressed = false;
        for index in pending.keys().copied().collect::<Vec<_>>() {
            let Some(p) = pending.get(&index) else {
                continue;
            };
            match p.rx.try_recv() {
                Ok(result) if result.generation == p.generation => {
                    let elapsed_ms = result.elapsed_ms;
                    pending.remove(&index);
                    progressed = true;
                    let name = &names[index];
                    match result.outcome {
                        crate::worker_manager::WorkerOutcome::Cancelled => {
                            // Shutdown began before this request
                            // started; provider never ran. Cached
                            // games preserved like other failures.
                            failed_sources.insert(name.clone());
                            diagnostics.push(format!(
                                "provider {name} duration_ms={elapsed_ms} games=0 result=cancelled"
                            ));
                        }
                        crate::worker_manager::WorkerOutcome::Panicked => {
                            // Worker retired by the manager; cached
                            // games are preserved via failed_sources.
                            failed_sources.insert(name.clone());
                            diagnostics.push(format!(
                                "provider {name} duration_ms={elapsed_ms} games=0 result=panic"
                            ));
                        }
                        crate::worker_manager::WorkerOutcome::Ok(games) => {
                            let had_cached = previous_cached
                                .iter()
                                .any(|g| g.source.eq_ignore_ascii_case(name));
                            if games.is_empty() && had_cached {
                                // BUG-070 preserved: a fast empty return
                                // against a populated cache looks like a
                                // transient read failure, not a genuine
                                // uninstall of everything.
                                failed_sources.insert(name.clone());
                                diagnostics.push(format!(
                                    "provider {name} duration_ms={elapsed_ms} games=0 result=empty-preserved"
                                ));
                            } else {
                                diagnostics.push(format!(
                                    "provider {name} duration_ms={elapsed_ms} games={} result=ok",
                                    games.len()
                                ));
                                slots[index] = Some(games);
                            }
                        }
                    }
                }
                Ok(_) => {} // stale generation from a timed-out run; ignore
                Err(mpsc::TryRecvError::Disconnected) => {
                    // Worker died without delivering a result (its
                    // channel closed): retire promptly instead of
                    // waiting out the full provider timeout.
                    let elapsed = p.started.elapsed().as_millis();
                    pending.remove(&index);
                    progressed = true;
                    let name = &names[index];
                    failed_sources.insert(name.clone());
                    diagnostics.push(format!(
                        "provider {name} duration_ms={elapsed} games=0 result=panic"
                    ));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let now = Instant::now();
        let expired: Vec<usize> = pending
            .iter()
            .filter(|(_, p)| now >= p.deadline)
            .map(|(i, _)| *i)
            .collect();
        for index in expired {
            if let Some(p) = pending.remove(&index) {
                p.cancel_flag.store(true, Ordering::Relaxed);
                let name = &names[index];
                failed_sources.insert(name.clone());
                diagnostics.push(format!(
                    "provider {name} duration_ms={} games=0 result=timeout",
                    p.started.elapsed().as_millis()
                ));
                progressed = true;
            }
        }
        if progressed {
            continue;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let batches: Vec<Vec<DetectedGame>> = slots.into_iter().flatten().collect();
    let (games, dedup_diags) =
        merge_preserving_failed_provider_games(batches, &failed_sources, previous_cached);
    diagnostics.extend(dedup_diags);
    (games, diagnostics)
}

/// Discover using the process-wide bounded worker manager.
pub fn discover_with_timeouts(
    providers: Vec<Box<dyn GameProvider + Send>>,
    previous_cached: &[DetectedGame],
    per_provider_timeout: Duration,
    cancel: &AtomicBool,
) -> (Vec<DetectedGame>, Vec<String>) {
    discover_with_timeouts_managed(
        crate::worker_manager::global_discovery_workers(),
        providers,
        previous_cached,
        per_provider_timeout,
        cancel,
    )
}

pub use crate::library_cache::{load_library_cache, save_library_cache_atomic};

#[cfg(test)]
#[path = "scan_service_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scan_panic_tests.rs"]
mod panic_tests;

#[cfg(test)]
#[path = "scan_service_worker_tests.rs"]
mod worker_tests;
