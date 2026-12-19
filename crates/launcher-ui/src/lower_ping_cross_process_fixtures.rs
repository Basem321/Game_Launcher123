//! Shared fixtures for the cross-process tests: isolated temp data
//! directories, seeded stores, raw JSON assertions, and lock-trace
//! parsing.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

static SEQ: AtomicU64 = AtomicU64::new(0);
pub(super) static CROSS_PROCESS_SERIAL: Mutex<()> = Mutex::new(());

pub(super) fn test_root(label: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui")
        .join(format!(
            "cross-process-{label}-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn setup(label: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = test_root(label);
    let data_dir = base.join("data");
    let trace = base.join("tx-trace.log");
    seed_stores(&data_dir);
    (base, data_dir, trace)
}

pub(super) fn seed_stores(data_dir: &Path) {
    fs::create_dir_all(data_dir).unwrap();
    fs::write(
        data_dir.join("settings.json"),
        r#"{"SoundsEnabled":true,"SoundVolume":0.4,"GameGuardEnabled":true,"LowerPingEnabled":false,"UnknownFutureKey":7,"Nested":{"keep":true}}"#,
    )
    .unwrap();
    fs::write(
        data_dir.join("features.json"),
        r#"{"use_tauri_launcher":true,"accent_per_game":true,"playtime_lastplayed":true,"pin_collections":true,"images_per_slice":false,"hotkey_search":true,"tray_single_instance":true,"welcome_first_run":true,"xinput":true,"themes_json":false,"cinematic_mode":false,"settings_export_import":false,"network_path_engine":false,"guard_controls":true,"global_hotkey":null,"UnknownFeatureKey":"keep"}"#,
    )
    .unwrap();
}

pub(super) fn read_json(data_dir: &Path, name: &str) -> Value {
    let text = fs::read_to_string(data_dir.join(name))
        .unwrap_or_else(|error| panic!("read {name}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {name}: {error}\n{text}"))
}

pub(super) fn cleanup(base: &Path) {
    let _ = fs::remove_dir_all(base);
}

/// Parsed trace line: `(kind, pid, role, abandoned)`. `WAIT` lines
/// (written after `CreateMutexW`, before `WaitForSingleObject`) are
/// exposed separately through `trace_wait_pids`.
pub(super) fn trace_entries(trace: &Path) -> Vec<(String, u32, String, bool)> {
    let text = fs::read_to_string(trace).unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let kind = parts.next()?.to_owned();
            if kind == "WAIT" {
                return None;
            }
            let pid = parts.next()?.strip_prefix("pid=")?.parse().ok()?;
            let role = parts.next()?.strip_prefix("role=")?.to_owned();
            let abandoned = parts.next()?.strip_prefix("abandoned=")? == "true";
            Some((kind, pid, role, abandoned))
        })
        .collect()
}

pub(super) fn trace_wait_pids(trace: &Path) -> Vec<u32> {
    let text = fs::read_to_string(trace).unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            if parts.next()? != "WAIT" {
                return None;
            }
            parts.next()?.strip_prefix("pid=")?.parse().ok()
        })
        .collect()
}

/// Records in the trace that the parent deliberately terminated `pid`
/// while it owned the lock (the killed process cannot write a RELEASE).
pub(super) fn note_killed(trace: &Path, pid: u32) {
    use std::io::Write;
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(trace) {
        let _ = writeln!(file, "KILLED pid={pid} role=parent abandoned=false");
    }
}

/// Waits deterministically for `pid`'s `WAIT` trace line (the child has
/// called `CreateMutexW` and is about to block in `WaitForSingleObject`).
pub(super) fn wait_for_trace_wait(trace: &Path, pid: u32, timeout: std::time::Duration) {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if trace_wait_pids(trace).contains(&pid) {
            return;
        }
        if std::time::Instant::now() >= deadline {
            let text = fs::read_to_string(trace).unwrap_or_default();
            panic!("timed out waiting for WAIT trace of pid {pid}; trace:\n{text}");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Verifies the lock trace never has two live owners at once. An
/// `ACQUIRE` marked `abandoned=true` (`WAIT_ABANDONED`) or a parent
/// `KILLED` record releases the previous dead owner's slot.
pub(super) fn assert_trace_mutual_exclusion(trace: &Path) {
    let entries = trace_entries(trace);
    assert!(!entries.is_empty(), "lock trace must not be empty");
    let mut holder: Option<u32> = None;
    for (kind, pid, role, abandoned) in &entries {
        match kind.as_str() {
            "ACQUIRE" => {
                if *abandoned {
                    holder = None;
                }
                assert!(
                    holder.is_none(),
                    "overlapping lock ownership: pid {pid} ({role}) acquired while {holder:?} held it; trace: {entries:?}"
                );
                holder = Some(*pid);
            }
            "RELEASE" => {
                assert_eq!(
                    holder,
                    Some(*pid),
                    "RELEASE without matching ACQUIRE for pid {pid} ({role}); trace: {entries:?}"
                );
                holder = None;
            }
            "KILLED" => {
                if holder == Some(*pid) {
                    holder = None;
                }
            }
            other => panic!("unknown trace event {other}: {entries:?}"),
        }
    }
    assert!(
        holder.is_none(),
        "lock still held at end of trace: {entries:?}"
    );
}
