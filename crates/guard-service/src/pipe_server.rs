//! Named Pipe server with SDDL SID DACL, overlapped stop wakeup, and client path validation.

use crate::engine::{status_response_from_disk, GuardEngine};
use crate::paths::log_msg;
use radial_core::guard::ProtectedList;
use radial_ipc::{read_request_frame, write_frame, Request, PIPE_NAME, PROTOCOL_VERSION, Response, MAX_FRAME_BYTES};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
    LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_ELEVATION, TOKEN_QUERY,
    TokenElevation,
};
use windows::Win32::Storage::FileSystem::{
    ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, ResetEvent,
    WaitForMultipleObjects, WaitForSingleObject, INFINITE, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

const WAIT_OBJECT_1: u32 = WAIT_OBJECT_0.0 + 1;
const PIPE_IO_TIMEOUT_MS: u32 = 10_000;
const CREATE_RETRY_DELAY_MS: u32 = 1_000;
const PIPE_MAX_INSTANCES: u32 = 16;

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Runs the blocking Named Pipe accept loop until `stop_event` is signaled.
pub fn run_pipe_loop(
    engine: Arc<Mutex<GuardEngine>>,
    stop_event: HANDLE,
    off_signal: Arc<AtomicBool>,
) {
    let (sddl, log_path, status_paths, status_warnings) = {
        let guard = engine.lock().unwrap();
        (
            build_sddl(&guard.cfg.allowed_user_sid),
            guard.paths.log_file.clone(),
            guard.paths.clone(),
            guard.profile_warnings(),
        )
    };

    let Ok(pipe_event) = (unsafe { CreateEventW(None, true, false, None) }) else {
        log_msg(&log_path, "CreateEventW failed for pipe overlapped");
        return;
    };

    let mut first_instance = true;
    let mut clients: Vec<JoinHandle<()>> = Vec::new();
    loop {
        if unsafe { WaitForSingleObject(stop_event, 0) }.0 == WAIT_OBJECT_0.0 {
            break;
        }
        clients.retain(|client| !client.is_finished());
        let pipe = match create_server_pipe(&sddl, first_instance) {
            Ok(h) => h,
            Err(e) => {
                log_msg(&log_path, &format!("CreateNamedPipeW failed: {e}; retrying"));
                if unsafe { WaitForSingleObject(stop_event, CREATE_RETRY_DELAY_MS) }.0
                    == WAIT_OBJECT_0.0
                {
                    break;
                }
                continue;
            }
        };
        first_instance = false;

        let mut ov = OVERLAPPED {
            hEvent: pipe_event,
            ..Default::default()
        };
        unsafe { let _ = ResetEvent(pipe_event); }
        let connect_res = unsafe { ConnectNamedPipe(pipe, Some(&mut ov)) };
        let connected = match connect_res {
            Ok(()) => true,
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.into() => true,
            Err(e) if e.code() == ERROR_IO_PENDING.into() => {
                let handles = [stop_event, pipe_event];
                let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                if wait.0 == WAIT_OBJECT_0.0 {
                    unsafe { let _ = CloseHandle(pipe); }
                    break;
                }
                if wait.0 == WAIT_OBJECT_1 {
                    let mut xfer = 0u32;
                    unsafe { GetOverlappedResult(pipe, &ov, &mut xfer, false) }.is_ok()
                } else {
                    false
                }
            }
            Err(_) => false,
        };

        if connected {
            let engine = Arc::clone(&engine);
            let off_signal = Arc::clone(&off_signal);
            let status_paths = status_paths.clone();
            let status_warnings = status_warnings.clone();
            let pipe_value = pipe.0 as usize;
            let stop_event_value = stop_event.0 as usize;
            clients.push(thread::spawn(move || {
                let pipe = HANDLE(pipe_value as *mut std::ffi::c_void);
                let stop_event = HANDLE(stop_event_value as *mut std::ffi::c_void);
                handle_client(
                    pipe,
                    &engine,
                    stop_event,
                    &off_signal,
                    &status_paths,
                    &status_warnings,
                );
                unsafe {
                    let _ = DisconnectNamedPipe(pipe);
                    let _ = CloseHandle(pipe);
                }
            }));
        } else {
            unsafe { let _ = DisconnectNamedPipe(pipe); }
            unsafe { let _ = CloseHandle(pipe); }
        }
    }

    for client in clients {
        let _ = client.join();
    }
    unsafe { let _ = CloseHandle(pipe_event); }
}

fn handle_client(
    pipe: HANDLE,
    engine: &Arc<Mutex<GuardEngine>>,
    stop_event: HANDLE,
    off_signal: &AtomicBool,
    status_paths: &crate::paths::GuardPaths,
    status_warnings: &[String],
) {
    let (install_dir, log_path) = {
        let guard = engine.lock().unwrap();
        (guard.cfg.install_dir.clone(), guard.paths.log_file.clone())
    };

    let mut client_pid: u32 = 0;
    if unsafe { GetNamedPipeClientProcessId(pipe, &mut client_pid) }.is_err() {
        return;
    }

    let Ok(mut stream) = PipeStream::new(pipe, stop_event) else {
        log_msg(&log_path, "CreateEventW failed for client I/O");
        return;
    };

    if let Err(reason) = verify_client_exe(client_pid, &install_dir) {
        log_msg(&log_path, &format!("Rejected IPC client PID {client_pid}: {reason}"));
        let _ = write_frame(
            &mut stream,
            &Response::Error {
                code: "UNAUTHORIZED_CLIENT".into(),
                msg: reason,
            },
        );
        return;
    }

    loop {
        let env = match read_request_frame(&mut stream) {
            Ok(env) => env,
            Err(error) => {
                if error.kind() != std::io::ErrorKind::UnexpectedEof
                    && error.kind() != std::io::ErrorKind::Interrupted
                {
                    let _ = write_frame(
                        &mut stream,
                        &Response::Error {
                            code: "BAD_REQUEST".into(),
                            msg: error.to_string(),
                        },
                    );
                }
                break;
            }
        };
        let resp = if env.v != PROTOCOL_VERSION {
            Response::Error {
                code: "BAD_VERSION".into(),
                msg: format!("unsupported protocol version {}", env.v),
            }
        } else if let Err(reason) = env.kind.validate() {
            Response::Error {
                code: "BAD_REQUEST".into(),
                msg: reason.into(),
            }
        } else if matches!(&env.kind, Request::Status) {
            status_response_from_disk(status_paths, status_warnings)
        } else if matches!(&env.kind, Request::Off) {
            // Signal a running activation before waiting for its mutex. It
            // stops after the current actuator and rolls back the journal.
            off_signal.store(true, Ordering::Release);
            engine.lock().unwrap().handle(env.kind)
        } else if request_requires_elevation(&env.kind) {
            match client_is_elevated(client_pid) {
                Ok(true) => engine.lock().unwrap().handle(env.kind),
                Ok(false) => Response::Error {
                    code: "ADMIN_REQUIRED".into(),
                    msg: "RecoverForceClear requires an elevated administrator client".into(),
                },
                Err(reason) => Response::Error {
                    code: "CLIENT_ELEVATION_UNKNOWN".into(),
                    msg: format!("cannot verify client elevation: {reason}"),
                },
            }
        } else {
            engine.lock().unwrap().handle(env.kind)
        };
        if write_frame(&mut stream, &resp).is_err() {
            break;
        }
    }
}

/// Overlapped pipe I/O so a stalled client cannot block service stop or hold
/// the single pipe instance forever.
struct PipeStream {
    handle: HANDLE,
    event: HANDLE,
    stop_event: HANDLE,
}

impl PipeStream {
    fn new(handle: HANDLE, stop_event: HANDLE) -> windows::core::Result<Self> {
        let event = unsafe { CreateEventW(None, true, false, None) }?;
        Ok(Self {
            handle,
            event,
            stop_event,
        })
    }

    fn read_bytes(&self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut overlapped = OVERLAPPED {
            hEvent: self.event,
            ..Default::default()
        };
        let mut transferred = 0u32;
        unsafe { let _ = ResetEvent(self.event); }
        let started = unsafe {
            ReadFile(
                self.handle,
                Some(buffer),
                Some(&mut transferred),
                Some(&mut overlapped),
            )
        };
        self.complete_io(started, &mut overlapped, transferred)
    }

    fn write_bytes(&self, buffer: &[u8]) -> io::Result<usize> {
        let mut overlapped = OVERLAPPED {
            hEvent: self.event,
            ..Default::default()
        };
        let mut transferred = 0u32;
        unsafe { let _ = ResetEvent(self.event); }
        let started = unsafe {
            WriteFile(
                self.handle,
                Some(buffer),
                Some(&mut transferred),
                Some(&mut overlapped),
            )
        };
        self.complete_io(started, &mut overlapped, transferred)
    }

    fn complete_io(
        &self,
        started: windows::core::Result<()>,
        overlapped: &mut OVERLAPPED,
        transferred: u32,
    ) -> io::Result<usize> {
        match started {
            Ok(()) => return Ok(transferred as usize),
            Err(e) if e.code() == ERROR_IO_PENDING.into() => {}
            Err(e) => return Err(io::Error::other(format!("pipe I/O failed: {e}"))),
        }

        let handles = [self.stop_event, self.event];
        let wait = unsafe { WaitForMultipleObjects(&handles, false, PIPE_IO_TIMEOUT_MS) };
        if wait.0 == WAIT_OBJECT_0.0 {
            self.cancel_io(overlapped);
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "guard stop requested",
            ));
        }
        if wait.0 == WAIT_OBJECT_1 {
            let mut done = 0u32;
            unsafe { GetOverlappedResult(self.handle, overlapped, &mut done, false) }
                .map_err(|e| io::Error::other(format!("pipe I/O completion failed: {e}")))?;
            return Ok(done as usize);
        }

        self.cancel_io(overlapped);
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "pipe I/O timed out",
        ))
    }

    fn cancel_io(&self, overlapped: &OVERLAPPED) {
        unsafe { let _ = CancelIoEx(self.handle, Some(overlapped)); }
        // Wait for the cancellation to complete before `overlapped` is dropped.
        unsafe { let _ = WaitForSingleObject(self.event, 5_000); }
        let mut done = 0u32;
        unsafe { let _ = GetOverlappedResult(self.handle, overlapped, &mut done, false); }
    }
}

impl Drop for PipeStream {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.event); }
    }
}

impl Read for PipeStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.read_bytes(buffer)
    }
}

impl Write for PipeStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.write_bytes(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn verify_client_exe(pid: u32, install_dir: &str) -> Result<(), String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| format!("cannot inspect client PID {pid}: {e}"))?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
    };
    unsafe { let _ = CloseHandle(handle); }
    ok.map_err(|e| format!("QueryFullProcessImageNameW failed: {e}"))?;

    let client_path = ProtectedList::normalize_path(&String::from_utf16_lossy(&buf[..len as usize]));
    let mut allowed_dir = ProtectedList::normalize_path(install_dir);
    if !allowed_dir.ends_with('/') {
        allowed_dir.push('/');
    }
    if client_path.starts_with(&allowed_dir) {
        Ok(())
    } else {
        Err("client executable is outside installed RadialGuard directory".into())
    }
}

fn request_requires_elevation(request: &radial_ipc::Request) -> bool {
    matches!(request, radial_ipc::Request::RecoverForceClear)
}

fn client_is_elevated(pid: u32) -> Result<bool, String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| format!("OpenProcess({pid}) failed: {e}"))?;
    let mut token = windows::Win32::Foundation::HANDLE::default();
    if let Err(error) = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } {
        unsafe { let _ = CloseHandle(process); }
        return Err(format!("OpenProcessToken({pid}) failed: {error}"));
    }

    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0u32;
    let result = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    unsafe {
        let _ = CloseHandle(token);
        let _ = CloseHandle(process);
    }
    result.map_err(|e| format!("GetTokenInformation(TokenElevation, {pid}) failed: {e}"))?;
    Ok(elevation.TokenIsElevated != 0)
}

fn build_sddl(user_sid: &Option<String>) -> String {
    match user_sid {
        Some(sid) if !sid.trim().is_empty() => {
            // GRGW: read + write data, but not WRITE_DAC/WRITE_OWNER.
            format!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;{})", sid.trim())
        }
        _ => String::from("D:(A;;GA;;;SY)(A;;GA;;;BA)"),
    }
}

fn create_server_pipe(sddl: &str, first_instance: bool) -> Result<HANDLE, String> {
    let sddl_w = to_wide(sddl);
    let mut psd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_w.as_ptr()),
            SDDL_REVISION_1,
            &mut psd,
            None,
        )
    }
    .map_err(|e| format!("SDDL conversion failed: {e}"))?;

    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: psd.0,
        bInheritHandle: false.into(),
    };

    let name_w = to_wide(PIPE_NAME);
    let mut open_mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first_instance {
        open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name_w.as_ptr()),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_MAX_INSTANCES,
            MAX_FRAME_BYTES as u32,
            MAX_FRAME_BYTES as u32,
            0,
            Some(&sa as *const _),
        )
    };
    unsafe { let _ = LocalFree(Some(HLOCAL(psd.0))); }

    if handle == INVALID_HANDLE_VALUE {
        Err("CreateNamedPipeW returned INVALID_HANDLE_VALUE".into())
    } else {
        Ok(handle)
    }
}

#[cfg(test)]
mod tests {
    use super::{build_sddl, request_requires_elevation};
    use radial_ipc::Request;

    #[test]
    fn user_acl_is_read_write_without_dac_control() {
        let sddl = build_sddl(&Some("S-1-5-21-100".into()));
        assert!(sddl.contains("(A;;GRGW;;;S-1-5-21-100)"));
        assert!(!sddl.contains("(A;;GA;;;S-1-5-21-100)"));
        assert!(build_sddl(&None).contains("(A;;GA;;;SY)(A;;GA;;;BA)"));
    }

    #[test]
    fn force_clear_is_the_only_request_that_requires_elevation() {
        assert!(request_requires_elevation(&Request::RecoverForceClear));
        assert!(!request_requires_elevation(&Request::Recover));
        assert!(!request_requires_elevation(&Request::Off));
    }
}
