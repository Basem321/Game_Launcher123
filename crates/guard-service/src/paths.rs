//! Service filesystem paths, atomic fsync writes, and lightweight file logging.

mod security;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
use windows::Win32::System::SystemInformation::GetSystemTime;

const MAX_LOG_BYTES: u64 = 1024 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
static LOG_MUTEX: Mutex<()> = Mutex::new(());

/// Standard directories and data files under `%ProgramData%\RadialGuard`.
#[derive(Debug, Clone)]
pub struct GuardPaths {
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub catalog_file: PathBuf,
    pub profiles_file: PathBuf,
    pub journal_file: PathBuf,
    pub log_file: PathBuf,
    pub tuning_gate_file: PathBuf,
    pub adaptive_memory_file: PathBuf,
    pub adaptive_baseline_file: PathBuf,
}

impl GuardPaths {
    /// Resolves paths under `%ProgramData%\RadialGuard` (or `RADIAL_GUARD_DATA_DIR` in debug/test).
    pub fn from_program_data() -> Self {
        #[cfg(any(debug_assertions, test))]
        if let Some(override_dir) =
            std::env::var_os("RADIAL_GUARD_DATA_DIR").filter(|v| !v.is_empty())
        {
            return Self::from_data_dir(PathBuf::from(override_dir));
        }
        let base = std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Self::from_data_dir(base.join("RadialGuard"))
    }

    /// Builds standard guard paths rooted at `data_dir`.
    pub fn from_data_dir(data_dir: PathBuf) -> Self {
        Self {
            config_file: data_dir.join("config.json"),
            catalog_file: data_dir.join("catalog.json"),
            profiles_file: data_dir.join("profiles.json"),
            journal_file: data_dir.join("journal.json"),
            log_file: data_dir.join("guard-service.log"),
            tuning_gate_file: data_dir.join("tuning_gate.json"),
            adaptive_memory_file: data_dir.join("adaptive_memory.json"),
            adaptive_baseline_file: data_dir.join("adaptive_baseline.json"),
            data_dir,
        }
    }

    /// Ensures `%ProgramData%\RadialGuard` exists.
    pub fn ensure_dir(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.data_dir)
    }

    /// Fails closed when the data directory owner or DACL lets a non-admin
    /// principal rewrite the catalog/journal/profile inputs consumed as SYSTEM.
    pub fn verify_secure_dir(&self) -> Result<(), String> {
        security::verify_secure_path(&self.data_dir, "data directory")
    }

    /// Verifies existing SYSTEM-consumed files in addition to the parent directory.
    pub fn verify_secure_input_files(&self) -> Result<(), String> {
        security::verify_secure_input_files(self)
    }
}

/// Returns current UTC timestamp in ISO-8601 format (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn utc_now_iso() -> String {
    let st = unsafe { GetSystemTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

/// Returns current Unix time in seconds for adaptive memory/baseline records.
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Returns current Unix time in milliseconds for adaptive session timing.
pub fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(0)
}

/// Generates a compact unique session identifier from timestamp + PID + counter.
pub fn new_session_id(counter: u64) -> String {
    let st = unsafe { GetSystemTime() };
    let pid = std::process::id();
    format!(
        "{:04}{:02}{:02}{:02}{:02}{:02}-{:04x}-{}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, pid, counter
    )
}

/// Writes `bytes` to a temp file, calls `sync_all` (`fsync`), and atomically renames it to `dest`.
pub fn write_atomic_fsync(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("data");
    let (tmp, mut file) = (0..100)
        .find_map(|_| {
            let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let name = format!("{file_name}.tmp-{}-{sequence}", std::process::id());
            let path = dest.with_file_name(name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => Some(Ok((path, file))),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(error) => Some(Err(error)),
            }
        })
        .unwrap_or_else(|| {
            Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "could not reserve a unique atomic-write temporary file",
            ))
        })?;
    let _cleanup = TempFileCleanup(tmp.clone());
    file.write_all(bytes)?;
    file.sync_all()?;
    let source_w: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
    let dest_w: Vec<u16> = dest.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        MoveFileExW(
            PCWSTR(source_w.as_ptr()),
            PCWSTR(dest_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(std::io::Error::other)
}

struct TempFileCleanup(PathBuf);

impl Drop for TempFileCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Appends one timestamped diagnostic line to `guard-service.log` (best effort).
pub fn log_msg(log_path: &Path, msg: &str) {
    let _guard = LOG_MUTEX
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::metadata(log_path).is_ok_and(|metadata| metadata.len() >= MAX_LOG_BYTES) {
        let rotated = log_path.with_extension("log.1");
        let _ = fs::remove_file(&rotated);
        if fs::rename(log_path, &rotated).is_err() {
            return;
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "[{}] {msg}", utc_now_iso());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_fsync_replaces_existing_file_without_removing_it_first() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!(
                "radial-guard-fsync-{}-{}",
                std::process::id(),
                new_session_id(1)
            ));
        let dest = dir.join("journal.json");

        write_atomic_fsync(&dest, b"first").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"first");
        write_atomic_fsync(&dest, b"second").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"second");
        assert!(!fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| entry
                .file_name()
                .to_string_lossy()
                .contains("journal.json.tmp-")));

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn log_msg_rotates_a_large_log_before_appending() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("radial-guard-log-{}", new_session_id(2)));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("guard-service.log");
        fs::write(&log, vec![b'x'; (MAX_LOG_BYTES + 1) as usize]).unwrap();

        log_msg(&log, "after rotation");

        assert!(log.with_extension("log.1").metadata().unwrap().len() >= MAX_LOG_BYTES);
        assert!(fs::read_to_string(&log).unwrap().contains("after rotation"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn guard_paths_respect_env_override_and_default_when_unset() {
        let prev = std::env::var_os("RADIAL_GUARD_DATA_DIR");
        std::env::remove_var("RADIAL_GUARD_DATA_DIR");
        let default_paths = GuardPaths::from_program_data();
        assert!(default_paths.data_dir.ends_with("RadialGuard"));

        let custom = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit/custom-guard");
        std::env::set_var("RADIAL_GUARD_DATA_DIR", &custom);
        let override_paths = GuardPaths::from_program_data();
        assert_eq!(override_paths.data_dir, custom);

        if let Some(val) = prev {
            std::env::set_var("RADIAL_GUARD_DATA_DIR", val);
        } else {
            std::env::remove_var("RADIAL_GUARD_DATA_DIR");
        }
    }
}
