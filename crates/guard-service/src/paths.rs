//! Service filesystem paths, atomic fsync writes, and lightweight file logging.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use windows::Win32::System::SystemInformation::GetSystemTime;

/// Standard directories and data files under `%ProgramData%\RadialGuard`.
#[derive(Debug, Clone)]
pub struct GuardPaths {
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub catalog_file: PathBuf,
    pub profiles_file: PathBuf,
    pub journal_file: PathBuf,
    pub log_file: PathBuf,
}

impl GuardPaths {
    /// Resolves paths under `%ProgramData%\RadialGuard` (never user profile paths).
    pub fn from_program_data() -> Self {
        let base = std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        let data_dir = base.join("RadialGuard");
        Self {
            config_file: data_dir.join("config.json"),
            catalog_file: data_dir.join("catalog.json"),
            profiles_file: data_dir.join("profiles.json"),
            journal_file: data_dir.join("journal.json"),
            log_file: data_dir.join("guard-service.log"),
            data_dir,
        }
    }

    /// Ensures `%ProgramData%\RadialGuard` exists.
    pub fn ensure_dir(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.data_dir)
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
    let tmp = dest.with_extension("json.tmp");
    {
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&tmp, dest)
}

/// Appends one timestamped diagnostic line to `guard-service.log` (best effort).
pub fn log_msg(log_path: &Path, msg: &str) {
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "[{}] {msg}", utc_now_iso());
    }
}
