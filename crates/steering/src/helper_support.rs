//! Windows-only helper support: explicit-SDDL named pipe server and a
//! fsynced route journal store compatible with the launcher's journal.

use radial_network_path::routes::{JournalStore, RouteJournal, RouteService, WindowsRouteBackend};
use radial_network_path::{EngineError, Result as NpResult};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::path::{Path, PathBuf};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL,
    INVALID_HANDLE_VALUE,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
    FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};

const MAX_FRAME: usize = 64 * 1024;

fn wide(value: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn create_pipe(pipe_name: &str, sddl: &str) -> Result<HANDLE, String> {
    let sddl_w = wide(sddl);
    let mut psd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_w.as_ptr()),
            SDDL_REVISION_1,
            &mut psd,
            None,
        )
    }
    .map_err(|e| format!("helper pipe SDDL conversion failed: {e}"))?;
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: psd.0,
        bInheritHandle: false.into(),
    };
    let name_w = wide(pipe_name);
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name_w.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            MAX_FRAME as u32,
            MAX_FRAME as u32,
            0,
            Some(&sa),
        )
    };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(psd.0)));
    }
    if handle == INVALID_HANDLE_VALUE {
        return Err(format!("CreateNamedPipeW failed: {}", unsafe {
            GetLastError().0
        }));
    }
    Ok(handle)
}

/// Serves newline-delimited JSON commands on `pipe_name` with `sddl`.
/// `handler` returns one JSON response per request line.
pub fn serve_pipe<F>(pipe_name: &str, sddl: &str, mut handler: F) -> Result<(), String>
where
    F: FnMut(&str) -> String,
{
    let mut stopping = false;
    while !stopping {
        let handle = create_pipe(pipe_name, sddl)?;
        let connected = unsafe { ConnectNamedPipe(handle, None) };
        if connected.is_err() {
            let code = unsafe { GetLastError() };
            if code != ERROR_PIPE_CONNECTED {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(format!("ConnectNamedPipe failed: {}", code.0));
            }
        }
        let file = unsafe { std::fs::File::from_raw_handle(handle.0 as RawHandle) };
        let reader_file = match file.try_clone() {
            Ok(clone) => clone,
            Err(error) => {
                unsafe {
                    let _ = DisconnectNamedPipe(handle);
                }
                return Err(format!("pipe clone failed: {error}"));
            }
        };
        let mut reader = BufReader::new(reader_file);
        let mut writer = file;
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let response = handler(line.trim());
                    if response.contains("\"stopping\":true") {
                        stopping = true;
                    }
                    let mut bytes = response.into_bytes();
                    bytes.push(b'\n');
                    if writer.write_all(&bytes).is_err() || writer.flush().is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        unsafe {
            let _ = DisconnectNamedPipe(handle);
            let _ = CloseHandle(handle);
        }
    }
    Ok(())
}

/// Client side: sends one JSON line and reads one JSON line response.
pub fn request(pipe_name: &str, request: &str, timeout_ms: u32) -> Result<String, String> {
    let name_w = wide(pipe_name);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms as u64);
    let handle = loop {
        match unsafe {
            CreateFileW(
                PCWSTR(name_w.as_ptr()),
                FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            )
        } {
            Ok(handle) => break handle,
            Err(error) if std::time::Instant::now() < deadline => {
                let _ = error;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(error) => return Err(format!("helper pipe unavailable: {error}")),
        }
    };
    let file = unsafe { std::fs::File::from_raw_handle(handle.0 as RawHandle) };
    let mut writer = file.try_clone().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(file);
    let mut line = request.to_owned();
    line.push('\n');
    writer
        .write_all(line.as_bytes())
        .and_then(|_| writer.flush())
        .map_err(|e| format!("helper pipe write failed: {e}"))?;
    let mut response = String::new();
    reader
        .read_line(&mut response)
        .map_err(|e| format!("helper pipe read failed: {e}"))?;
    if response.trim().is_empty() {
        return Err("helper closed the pipe without a response".into());
    }
    Ok(response)
}

pub struct FileJournalStore {
    path: PathBuf,
}

impl FileJournalStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl JournalStore for FileJournalStore {
    fn load_journal(&self) -> NpResult<RouteJournal> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(RouteJournal::default())
            }
            Err(error) => {
                return Err(EngineError::new(
                    "JournalReadFailed",
                    format!("route journal could not be read: {error}"),
                ))
            }
        };
        let journal: RouteJournal = serde_json::from_slice(&bytes).map_err(|_| {
            EngineError::new(
                "InvalidRouteJournal",
                "route journal is corrupt; original file preserved",
            )
        })?;
        journal.validate()?;
        Ok(journal)
    }

    fn save_journal(&self, journal: &RouteJournal) -> NpResult<()> {
        journal.validate()?;
        let bytes = serde_json::to_vec_pretty(journal).map_err(|error| {
            EngineError::new("JournalWriteFailed", format!("serialize failed: {error}"))
        })?;
        let tmp = self.path.with_extension("json.tmp");
        {
            use std::io::Write as _;
            let mut file = fs::File::create(&tmp).map_err(|error| {
                EngineError::new("JournalWriteFailed", format!("create failed: {error}"))
            })?;
            file.write_all(&bytes).map_err(|error| {
                EngineError::new("JournalWriteFailed", format!("write failed: {error}"))
            })?;
            file.sync_all().map_err(|error| {
                EngineError::new("JournalWriteFailed", format!("fsync failed: {error}"))
            })?;
        }
        fs::rename(&tmp, &self.path).map_err(|error| {
            EngineError::new("JournalWriteFailed", format!("rename failed: {error}"))
        })
    }
}

pub fn route_service(journal_path: &Path) -> RouteService {
    RouteService::new(
        Box::new(WindowsRouteBackend),
        Box::new(FileJournalStore::new(journal_path.to_path_buf())),
    )
}

/// Pure decision for the launcher-exit watcher: stop only when a launcher PID
/// was supplied and is no longer running.
pub fn should_stop_on_launcher_exit(watch_pid: Option<u32>, launcher_running: bool) -> bool {
    watch_pid.is_some() && !launcher_running
}

/// True when `pid` exists in a Toolhelp snapshot (no process handles opened; a failed snapshot = true).
pub fn process_alive(pid: u32) -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return true;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = false;
    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                if entry.th32ProcessID == pid {
                    found = true;
                    break;
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_exit_watch_stops_only_when_a_pid_was_given_and_is_gone() {
        assert!(!should_stop_on_launcher_exit(None, false));
        assert!(!should_stop_on_launcher_exit(None, true));
        assert!(!should_stop_on_launcher_exit(Some(42), true));
        assert!(should_stop_on_launcher_exit(Some(42), false));
    }

    #[test]
    fn process_alive_sees_own_pid_and_not_impossible_pid() {
        assert!(process_alive(std::process::id()));
        assert!(!process_alive(0xFFFF_FFF0));
    }
}
