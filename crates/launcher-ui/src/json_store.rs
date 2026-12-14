//! Unified crash-safe JSON persistence for launcher data files (BUG-090).
//!
//! Every writer of `%APPDATA%\RadialLauncher\*.json` must go through here:
//! - per-path in-process mutex plus a cross-process lock on a `{path}.lock`
//!   sidecar (`LockFileEx`), so concurrent processes cannot interleave
//!   read-modify-write cycles;
//! - atomic replacement via a unique temp file + `sync_all` + `MoveFileExW`
//!   (`MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`), unique per
//!   write so concurrent writers never share a temp name;
//! - a corrupt existing file is preserved verbatim to
//!   `{name}.corrupt-{unix_seconds}.bak` and the update is REFUSED â€” never
//!   silently reset to `{}` and overwritten (that destroyed DPAPI
//!   credentials stored in the same file).
//!
//! Readers keep their tolerant defaults; writers are strict.

use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    LockFileEx, MoveFileExW, UnlockFileEx, LOCKFILE_EXCLUSIVE_LOCK, MOVEFILE_REPLACE_EXISTING,
    MOVEFILE_WRITE_THROUGH,
};
use windows::Win32::System::IO::OVERLAPPED;

static PATH_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
static WRITE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn path_lock(path: &Path) -> Arc<Mutex<()>> {
    let registry = PATH_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let key = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut guard = registry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard
        .entry(key)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

/// RAII cross-process lock on the `{path}.lock` sidecar file.
struct FileLock {
    file: File,
    overlapped: Box<OVERLAPPED>,
}

impl FileLock {
    fn acquire(path: &Path) -> Result<Self, String> {
        let lock_path = PathBuf::from(format!("{}.lock", path.display()));
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|e| format!("open lock sidecar {}: {e}", lock_path.display()))?;
        let mut overlapped = Box::new(OVERLAPPED::default());
        // Lock the whole 0..MAX range in one byte-region of the sidecar.
        unsafe {
            LockFileEx(
                HANDLE(file.as_raw_handle()),
                LOCKFILE_EXCLUSIVE_LOCK,
                Some(0),
                u32::MAX,
                u32::MAX,
                overlapped.as_mut(),
            )
        }
        .map_err(|e| format!("lock sidecar {}: {e}", lock_path.display()))?;
        Ok(Self { file, overlapped })
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        unsafe {
            let _ = UnlockFileEx(
                HANDLE(self.file.as_raw_handle()),
                Some(0),
                u32::MAX,
                u32::MAX,
                self.overlapped.as_mut(),
            );
        }
    }
}

use std::os::windows::io::AsRawHandle;

/// Atomically replaces `path` with `bytes` (unique temp + fsync + rename).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data.json");
    let mut tmp_path = None;
    let mut tmp_file = None;
    for _ in 0..100 {
        let seq = WRITE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate =
            path.with_file_name(format!("{file_name}.tmp-{}-{seq}", std::process::id()));
        match OpenOptions::new()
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
            Err(e) => return Err(e.to_string()),
        }
    }
    let tmp_path = tmp_path.ok_or_else(|| "could not reserve a unique temp file".to_string())?;
    let cleanup = TempCleanup(tmp_path.clone());
    let mut file = tmp_file.expect("temp file reserved above");
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    move_replace(&tmp_path, path)?;
    drop(cleanup);
    Ok(())
}

struct TempCleanup(PathBuf);
impl Drop for TempCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn move_replace(from: &Path, to: &Path) -> Result<(), String> {
    let from_w: Vec<u16> = from
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let to_w: Vec<u16> = to
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        MoveFileExW(
            windows::core::PCWSTR(from_w.as_ptr()),
            windows::core::PCWSTR(to_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(|e| e.to_string())
}

use std::os::windows::ffi::OsStrExt;

/// Serializes `value` pretty and stores it atomically (no read-modify).
pub fn store_json_value<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let binding = path_lock(path);
    let _lock = binding.lock().unwrap_or_else(|p| p.into_inner());
    let _file_lock = FileLock::acquire(path)?;
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    write_atomic(path, json.as_bytes())
}

/// Reads the current object (missing file = empty object). A present but
/// corrupt/non-object file is preserved and reported as an error so the
/// caller cannot silently overwrite it on the next save.
fn read_object_for_update(path: &Path) -> Result<Map<String, Value>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Map::new());
        }
        Err(e) => return Err(e.to_string()),
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(preserve_corrupt(path, &bytes, "root is not a JSON object")),
        Err(error) => Err(preserve_corrupt(
            path,
            &bytes,
            &format!("invalid JSON ({error})"),
        )),
    }
}

fn preserve_corrupt(path: &Path, bytes: &[u8], reason: &str) -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let archive = PathBuf::from(format!("{}.corrupt-{secs}.bak", path.display()));
    match write_atomic(&archive, bytes) {
        Ok(()) => format!(
            "{} is corrupt ({reason}); original preserved at {} and NOT overwritten",
            path.display(),
            archive.display()
        ),
        Err(e) => format!(
            "{} is corrupt ({reason}); preservation failed ({e}); NOT overwritten",
            path.display()
        ),
    }
}

/// Locked read-modify-write of a JSON object file. `mutate` runs under
/// both locks; if it returns Err nothing is written. Returns the object
/// as stored.
pub fn update_json_object<F>(path: &Path, mutate: F) -> Result<Value, String>
where
    F: FnOnce(&mut Map<String, Value>) -> Result<(), String>,
{
    let binding = path_lock(path);
    let _lock = binding.lock().unwrap_or_else(|p| p.into_inner());
    let _file_lock = FileLock::acquire(path)?;
    let mut object = read_object_for_update(path)?;
    mutate(&mut object)?;
    let value = Value::Object(object);
    let json = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    write_atomic(path, json.as_bytes())?;
    Ok(value)
}

#[cfg(test)]
#[path = "json_store_tests.rs"]
mod tests;
