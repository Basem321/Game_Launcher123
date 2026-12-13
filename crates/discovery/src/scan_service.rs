//! Discovery scan service matching the established rescan semantics:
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
    /// Matches the established `SaveCache` field (ISO-8601 round-trip format).
    #[serde(rename = "generatedAt", default)]
    generated_at: String,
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
        // BUG-070: source matching is case-insensitive (a legacy cache
        // entry with source "steam" must survive provider "Steam").
        let failed_lower: HashSet<String> = failed_sources
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        let preserved: Vec<DetectedGame> = previous_cached
            .iter()
            .filter(|game| failed_lower.contains(&game.source.to_ascii_lowercase()))
            .cloned()
            .collect();
        if !preserved.is_empty() {
            all_batches.push(preserved);
        }
    }
    dedup::merge_and_dedup_with_diagnostics(&all_batches)
}

/// Run every provider concurrently (bounded by the provider
/// count, at most one worker thread per provider), each with its
/// own deadline and cooperative cancellation flag. A slow provider
/// can delay neither the others nor the caller past its deadline:
/// it is marked failed, its cached games are preserved by the
/// merge step, and a structured timing line is emitted for every
/// provider (`provider <name> duration_ms=<n> games=<n>
/// result=ok|timeout|cancelled|empty-preserved`) so slow sources
/// are identifiable from the discovery log alone.
pub fn discover_with_timeouts(
    providers: Vec<Box<dyn GameProvider + Send>>,
    previous_cached: &[DetectedGame],
    per_provider_timeout: Duration,
    cancel: &AtomicBool,
) -> (Vec<DetectedGame>, Vec<String>) {
    use std::collections::HashMap as StdMap;
    use std::sync::Arc;

    struct Pending {
        deadline: Instant,
        cancel_flag: Arc<AtomicBool>,
        started: Instant,
    }

    let mut diagnostics = Vec::new();
    let mut failed_sources = HashSet::new();
    // Results land by provider index so batch order (provider
    // priority for dedup) is preserved despite completion order.
    let mut slots: Vec<Option<Vec<DetectedGame>>> = providers.iter().map(|_| None).collect();
    let (tx, rx) = mpsc::channel::<(usize, u64, Vec<DetectedGame>)>();
    let mut pending: StdMap<usize, Pending> = StdMap::new();
    let names: Vec<String> = providers.iter().map(|p| p.name().to_owned()).collect();
    let scan_start = Instant::now();

    for (index, provider) in providers.into_iter().enumerate() {
        let name = names[index].clone();
        if cancel.load(Ordering::Relaxed) {
            failed_sources.insert(name.clone());
            diagnostics.push(format!(
                "provider {name} duration_ms={} games=0 result=cancelled",
                scan_start.elapsed().as_millis()
            ));
            continue;
        }
        let provider_cancel = Arc::new(AtomicBool::new(false));
        let thread_cancel = Arc::clone(&provider_cancel);
        let thread_tx = tx.clone();
        let started = Instant::now();
        std::thread::spawn(move || {
            let result = provider.discover_cancellable(&thread_cancel);
            let elapsed = started.elapsed().as_millis() as u64;
            let _ = thread_tx.send((index, elapsed, result));
        });
        pending.insert(
            index,
            Pending {
                deadline: started + per_provider_timeout,
                cancel_flag: provider_cancel,
                started,
            },
        );
    }
    drop(tx);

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
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok((index, elapsed_ms, games)) => {
                pending.remove(&index);
                let name = &names[index];
                let had_cached = previous_cached
                    .iter()
                    .any(|g| g.source.eq_ignore_ascii_case(name));
                if games.is_empty() && had_cached {
                    // BUG-070 preserved: a fast empty return against
                    // a populated cache looks like a transient read
                    // failure, not a genuine uninstall of everything.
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
            Err(mpsc::RecvTimeoutError::Timeout) => {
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
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                for (index, p) in pending.drain() {
                    let name = &names[index];
                    failed_sources.insert(name.clone());
                    diagnostics.push(format!(
                        "provider {name} duration_ms={} games=0 result=timeout",
                        p.started.elapsed().as_millis()
                    ));
                }
            }
        }
    }

    let batches: Vec<Vec<DetectedGame>> = slots.into_iter().flatten().collect();
    let (games, dedup_diags) =
        merge_preserving_failed_provider_games(batches, &failed_sources, previous_cached);
    diagnostics.extend(dedup_diags);
    (games, diagnostics)
}

pub fn load_library_cache(path: &Path) -> Vec<DetectedGame> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    // BUG-082: tolerate a BOM-prefixed cache instead of discarding it.
    let raw = raw.trim_start_matches('\u{feff}');
    if raw.trim_start().starts_with('{') {
        serde_json::from_str::<LibraryV2Cache>(raw)
            .map(|c| if c.schema == 2 { c.games } else { Vec::new() })
            .unwrap_or_default()
    } else {
        serde_json::from_str::<Vec<DetectedGame>>(raw).unwrap_or_default()
    }
}

pub fn save_library_cache_atomic(path: &Path, games: &[DetectedGame]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // BUG-082: preserve an existing corrupt cache verbatim before any
    // overwrite, so a later save cannot destroy the only copy.
    if let Ok(existing) = fs::read(path) {
        let parseable = serde_json::from_slice::<LibraryV2Cache>(&existing)
            .map(|c| c.schema == 2)
            .unwrap_or(false)
            || serde_json::from_slice::<Vec<DetectedGame>>(&existing).is_ok();
        if !parseable {
            let backup = path.with_extension("json.bak");
            let _ = write_bytes_atomic(&backup, &existing);
        }
    }
    let payload = LibraryV2Cache {
        schema: 2,
        generated_at: utc_now_iso8601(),
        games: games.to_vec(),
    };
    let json = serde_json::to_vec_pretty(&payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_bytes_atomic(path, &json)
}

/// Unique-temp + fsync + rename (BUG-058): the previous fixed
/// `{path}.tmp` name raced between concurrent writers and had no
/// durability sync before the rename.
fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("library.json");
    let mut tmp_path = None;
    let mut tmp_file = None;
    for _ in 0..100 {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate =
            path.with_file_name(format!("{file_name}.tmp-{}-{seq}", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                tmp_path = Some(candidate);
                tmp_file = Some(file);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let tmp_path = tmp_path.ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "could not reserve a unique temp file",
        )
    })?;
    let cleanup = TempCleanup(tmp_path.clone());
    let mut file = tmp_file.expect("temp reserved above");
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp_path, path)?;
    drop(cleanup);
    Ok(())
}

struct TempCleanup(PathBuf);
impl Drop for TempCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ` (no extra time dependency).
fn utc_now_iso8601() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let (hour, minute, second) = (
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60,
    );
    // Civil-from-days algorithm (Howard Hinnant), epoch 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
#[path = "scan_service_tests.rs"]
mod tests;
