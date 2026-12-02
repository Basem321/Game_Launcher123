//! Service filesystem paths, atomic fsync writes, and lightweight file logging.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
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
    /// Resolves paths under `%ProgramData%\RadialGuard` (or `RADIAL_GUARD_DATA_DIR` when set).
    pub fn from_program_data() -> Self {
        let data_dir = std::env::var_os("RADIAL_GUARD_DATA_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let base = std::env::var_os("ProgramData")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
                base.join("RadialGuard")
            });
        Self::from_data_dir(data_dir)
    }

    /// Builds standard guard paths rooted at `data_dir`.
    pub fn from_data_dir(data_dir: PathBuf) -> Self {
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

/// Appends one timestamped diagnostic line to `guard-service.log` (best effort).
pub fn log_msg(log_path: &Path, msg: &str) {
    if let Some(parent) = log_path.parent() {
        let _ = fs::create_dir_all(parent);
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
            .join(format!("radial-guard-fsync-{}-{}", std::process::id(), new_session_id(1)));
        let dest = dir.join("journal.json");

        write_atomic_fsync(&dest, b"first").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"first");
        write_atomic_fsync(&dest, b"second").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"second");
        assert!(!dest.with_extension("json.tmp").exists());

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
