//! Shared serialization boundary for `settings.json` and `features.json`.
//!
//! Every launcher command or background helper that reads or writes either
//! file acquires this lock first: `set_lower_ping_enabled`,
//! `set_launcher_settings`, `set_features`, `get_launcher_settings`,
//! `get_features`, and media credential updates (`set_media_credentials`,
//! which writes DPAPI fields into `settings.json`). The lock spans a full
//! read-modify-write or the two-file Lower Ping transaction, so writers in
//! one process or in separate OS processes cannot interleave stale
//! full-object snapshots or observe a half-finished transaction.
//!
//! Cross-process primitive: a Windows named mutex
//! (`Local\RadialLauncher.SettingsTx.<sha256>`) whose identity is the
//! SHA-256 of the canonicalized, lowercased effective data directory
//! (`FeaturesConfig::resolve_data_dir()`, honoring
//! `RADIAL_LAUNCHER_DATA_DIR`). Equivalent textual paths (case, `..`,
//! forward slashes, short names) resolve to the same canonical path and
//! therefore the same mutex; independent data directories get distinct
//! mutexes. The mutex is created with default (same-user) security, is
//! not inheritable, and is acquired with `WaitForSingleObject` using a
//! bounded timeout. `WAIT_ABANDONED` (a previous owner process died while
//! holding it) is treated as acquired and recorded; the OS releases the
//! mutex automatically on process termination, so there is no stale
//! lock file to clean up. `Local\` scopes the mutex to the current logon
//! session, which is where all cooperating launcher processes for one
//! user profile run.
//!
//! Lock ordering (always outermost first):
//! `cross-process named mutex` -> `in-process transaction mutex` ->
//! artwork configuration lock (credentials only) -> `json_store`
//! per-path mutex -> `{path}.lock` sidecar. Never acquire the settings
//! transaction lock while holding a `json_store` lock or the artwork
//! configuration lock, and never acquire it recursively.
//!
//! Cross-file persistence is not atomic: each file write is crash-safe
//! (`write_atomic`), but a process that dies between the two Lower Ping
//! writes can leave `LowerPingEnabled=true` with
//! `network_path_engine=false`. That partial state is surfaced as
//! degraded on reload and recovered by toggling Lower the Ping! off and
//! on again (or by a later ON, which completes both fields under this
//! lock). Non-cooperating external editors do not take this mutex; the
//! per-file `json_store` sidecar locks still protect each cooperating
//! read-modify-write.

use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

static SETTINGS_TRANSACTION_LOCK: Mutex<()> = Mutex::new(());

/// Bounded wait for the cross-process transaction mutex.
const TRANSACTION_LOCK_TIMEOUT_MS: u32 = 10_000;

fn canonical_data_dir_identity(data_dir: &Path) -> String {
    // Create the directory first so canonicalize resolves the real path
    // even on first launch (fresh data dir). Fall back to an absolute
    // path if the directory cannot be resolved.
    let _ = fs::create_dir_all(data_dir);
    let resolved: PathBuf = fs::canonicalize(data_dir).unwrap_or_else(|_| {
        if data_dir.is_absolute() {
            data_dir.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(data_dir))
                .unwrap_or_else(|_| data_dir.to_path_buf())
        }
    });
    resolved.to_string_lossy().to_lowercase()
}

fn settings_transaction_mutex_name(data_dir: &Path) -> String {
    let identity = canonical_data_dir_identity(data_dir);
    let digest = Sha256::digest(identity.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    format!("Local\\RadialLauncher.SettingsTx.{hex}")
}

fn transaction_lock_timeout_ms() -> u32 {
    #[cfg(test)]
    if let Ok(raw) = std::env::var("RADIAL_TX_TEST_LOCK_TIMEOUT_MS") {
        if let Ok(ms) = raw.trim().parse::<u32>() {
            return ms;
        }
    }
    TRANSACTION_LOCK_TIMEOUT_MS
}

#[cfg(test)]
fn trace_lock_event(kind: &str, abandoned: bool) {
    let Some(path) = std::env::var_os("RADIAL_TX_TRACE_FILE") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    use std::io::Write;
    let role = std::env::var("RADIAL_TX_CHILD_ROLE").unwrap_or_default();
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        // Single write call so concurrent `WAIT` appends from other
        // processes cannot interleave inside a line.
        let line = format!(
            "{kind} pid={} role={role} abandoned={abandoned}\n",
            std::process::id()
        );
        let _ = file.write_all(line.as_bytes());
    }
}

/// RAII ownership of the Windows named transaction mutex. Ownership is
/// thread-affine (a Windows mutex must be released by the acquiring
/// thread); the guard holds a `MutexGuard` (which is `!Send`), so the
/// compiler prevents moving it across threads.
struct OsTransactionLock {
    handle: HANDLE,
    _abandoned: bool,
}

impl OsTransactionLock {
    fn acquire(data_dir: &Path, timeout_ms: u32) -> Result<Self, String> {
        let name = settings_transaction_mutex_name(data_dir);
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let handle =
            unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }.map_err(|error| {
                format!(
                    "the data store lock could not be created (Windows error {})",
                    error.code().0
                )
            })?;
        #[cfg(test)]
        trace_lock_event("WAIT", false);
        let wait = unsafe { WaitForSingleObject(handle, timeout_ms) };
        let abandoned = if wait.0 == WAIT_OBJECT_0.0 {
            false
        } else if wait.0 == WAIT_ABANDONED.0 {
            // Previous owner process terminated while holding the mutex.
            // We now own it; callers re-read authoritative state.
            true
        } else {
            unsafe {
                let _ = CloseHandle(handle);
            }
            if wait.0 == WAIT_TIMEOUT.0 {
                return Err("the data store is busy or locked; try again".to_owned());
            }
            return Err("the data store lock could not be acquired".to_owned());
        };
        #[cfg(test)]
        trace_lock_event("ACQUIRE", abandoned);
        Ok(Self {
            handle,
            _abandoned: abandoned,
        })
    }

    #[cfg(test)]
    fn was_abandoned(&self) -> bool {
        self._abandoned
    }
}

impl Drop for OsTransactionLock {
    fn drop(&mut self) {
        #[cfg(test)]
        trace_lock_event("RELEASE", self._abandoned);
        unsafe {
            let _ = ReleaseMutex(self.handle);
            let _ = CloseHandle(self.handle);
        }
    }
}

/// Held for the complete settings/features read-modify-write or Lower
/// Ping two-store transaction. Field order releases the in-process
/// mutex first, then the cross-process mutex (reverse acquisition).
pub(crate) struct SettingsTransactionGuard {
    _in_process: MutexGuard<'static, ()>,
    _os: OsTransactionLock,
}

impl SettingsTransactionGuard {
    /// True when this acquisition recovered an abandoned mutex left by
    /// a terminated process (`WAIT_ABANDONED`).
    #[cfg(test)]
    pub(crate) fn was_abandoned(&self) -> bool {
        self._os.was_abandoned()
    }
}

/// Acquires the cross-process lock, then the in-process mutex.
pub(crate) fn lock_settings_transaction() -> Result<SettingsTransactionGuard, String> {
    let data_dir = crate::features::FeaturesConfig::resolve_data_dir();
    lock_settings_transaction_at(&data_dir, transaction_lock_timeout_ms())
}

fn lock_settings_transaction_at(
    data_dir: &Path,
    timeout_ms: u32,
) -> Result<SettingsTransactionGuard, String> {
    let os = OsTransactionLock::acquire(data_dir, timeout_ms)?;
    let in_process = SETTINGS_TRANSACTION_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(SettingsTransactionGuard {
        _in_process: in_process,
        _os: os,
    })
}

/// Test-only acquisition for a specific data directory and timeout.
#[cfg(test)]
pub(crate) fn lock_settings_transaction_at_dir(
    data_dir: &Path,
    timeout_ms: u32,
) -> Result<SettingsTransactionGuard, String> {
    lock_settings_transaction_at(data_dir, timeout_ms)
}

#[cfg(test)]
#[path = "settings_concurrency_tests.rs"]
mod tests;

/// Deterministic test probe: reports whether the in-process boundary is
/// currently held by another caller without blocking.
#[cfg(test)]
pub(crate) fn try_lock_settings_transaction() -> Option<MutexGuard<'static, ()>> {
    SETTINGS_TRANSACTION_LOCK.try_lock().ok()
}
