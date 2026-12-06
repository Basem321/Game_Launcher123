//! Discovery scan service matching C# `GameDiscoveryService.RescanAsync` semantics:
//! per-provider timeouts, cancellation, merging cached games on provider failure,
//! and atomic `library.json` v2 cache persistence.

use crate::dedup;
use crate::providers::GameProvider;
use radial_core::models::DetectedGame;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Debug, Serialize, Deserialize)]
struct LibraryV2Cache {
    schema: u32,
    #[serde(default)]
    games: Vec<DetectedGame>,
}

pub fn merge_preserving_failed_provider_games(
    fresh_batches: Vec<Vec<DetectedGame>>,
    failed_sources: &HashSet<String>,
    previous_cached: &[DetectedGame],
) -> (Vec<DetectedGame>, Vec<String>) {
    let mut all_batches = fresh_batches;
    if !failed_sources.is_empty() {
        let preserved: Vec<DetectedGame> = previous_cached
            .iter()
            .filter(|game| failed_sources.contains(&game.source))
            .cloned()
            .collect();
        if !preserved.is_empty() {
            all_batches.push(preserved);
        }
    }
    dedup::merge_and_dedup_with_diagnostics(&all_batches)
}

pub fn discover_with_timeouts(
    providers: Vec<Box<dyn GameProvider + Send>>,
    previous_cached: &[DetectedGame],
    per_provider_timeout: Duration,
    cancel: &AtomicBool,
) -> (Vec<DetectedGame>, Vec<String>) {
    let mut batches = Vec::new();
    let mut failed_sources = HashSet::new();
    let mut diagnostics = Vec::new();

    for provider in providers {
        if cancel.load(Ordering::Relaxed) {
            failed_sources.insert(provider.name().to_owned());
            diagnostics.push(format!("discovery cancelled before {}", provider.name()));
            continue;
        }
        let name = provider.name().to_owned();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = provider.discover();
            let _ = tx.send(result);
        });
        let deadline = Instant::now() + per_provider_timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                failed_sources.insert(name.clone());
                diagnostics.push(format!("provider {name} cancelled"));
                break;
            }
            let wait = deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(50));
            match rx.recv_timeout(wait) {
                Ok(games) => {
                    batches.push(games);
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
                Err(_) => {
                    failed_sources.insert(name.clone());
                    diagnostics.push(format!(
                        "provider {name} timed out/failed; preserving cached games"
                    ));
                    break;
                }
            }
        }
    }

    let (games, dedup_diags) =
        merge_preserving_failed_provider_games(batches, &failed_sources, previous_cached);
    diagnostics.extend(dedup_diags);
    (games, diagnostics)
}

pub fn load_library_cache(path: &Path) -> Vec<DetectedGame> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    if raw.trim_start().starts_with('{') {
        serde_json::from_str::<LibraryV2Cache>(&raw)
            .map(|c| if c.schema == 2 { c.games } else { Vec::new() })
            .unwrap_or_default()
    } else {
        serde_json::from_str::<Vec<DetectedGame>>(&raw).unwrap_or_default()
    }
}

pub fn save_library_cache_atomic(path: &Path, games: &[DetectedGame]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = LibraryV2Cache {
        schema: 2,
        games: games.to_vec(),
    };
    let json = serde_json::to_vec_pretty(&payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let reloaded = load_library_cache(&path);
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded[0].unique_id, "slow_1");
        let _ = fs::remove_dir_all(&dir);
    }
}
