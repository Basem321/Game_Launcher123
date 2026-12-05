//! Local user-session pipe: launcher clients go through the agent, which alone calls the service.

use crate::detector::AgentStatus;
use crate::pipe_client::send_request;
use radial_ipc::{
    read_request_frame, write_frame, Request, Response, AGENT_PIPE_NAME, MAX_FRAME_BYTES,
    PROTOCOL_VERSION,
};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
    LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{
    ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, OpenProcessToken, ResetEvent, WaitForSingleObject,
};

const PIPE_IO_TIMEOUT_MS: u32 = 5_000;
const PIPE_STOP_POLL_MS: u32 = 200;

pub fn spawn(stop: Arc<AtomicBool>, status: Arc<Mutex<AgentStatus>>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let pipe = match create_pipe() {
                Ok(pipe) => pipe,
                Err(_) => {
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            if connect_pipe(pipe, &stop) {
                handle_client(pipe, &status, &stop);
                unsafe {
                    let _ = DisconnectNamedPipe(pipe);
                }
            }
            unsafe {
                let _ = CloseHandle(pipe);
            }
        }
    })
}

fn connect_pipe(pipe: HANDLE, stop: &AtomicBool) -> bool {
    let event = match unsafe { CreateEventW(None, true, false, None) } {
        Ok(event) => event,
        Err(_) => return false,
    };
    let mut overlapped = OVERLAPPED {
        hEvent: event,
        ..Default::default()
    };
    unsafe { let _ = ResetEvent(event); }
    let connected = match unsafe { ConnectNamedPipe(pipe, Some(&mut overlapped)) } {
        Ok(()) => true,
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.into() => true,
        Err(e) if e.code() == ERROR_IO_PENDING.into() => loop {
            if stop.load(Ordering::Relaxed) {
                unsafe {
                    let _ = CancelIoEx(pipe, Some(&overlapped));
                    let _ = WaitForSingleObject(event, PIPE_IO_TIMEOUT_MS);
                }
                let mut transferred = 0u32;
                unsafe { let _ = GetOverlappedResult(pipe, &overlapped, &mut transferred, false); }
                break false;
            }
            if unsafe { WaitForSingleObject(event, PIPE_STOP_POLL_MS) }.0 == WAIT_OBJECT_0.0 {
                let mut transferred = 0u32;
                break unsafe { GetOverlappedResult(pipe, &overlapped, &mut transferred, false) }
                    .is_ok();
            }
        },
        Err(_) => false,
    };
    unsafe { let _ = CloseHandle(event); }
    connected
}

fn handle_client(
    pipe: HANDLE,
    status: &Arc<Mutex<AgentStatus>>,
    stop: &Arc<AtomicBool>,
) {
    let mut stream = match AgentPipeStream::new(pipe, Arc::clone(stop)) {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let response = match read_request_frame(&mut stream) {
        Ok(envelope) if envelope.v != PROTOCOL_VERSION => Response::Error {
            code: "BAD_VERSION".into(),
            msg: format!("unsupported protocol version {}", envelope.v),
        },
        Ok(envelope) => match envelope.kind.validate() {
            Err(reason) => Response::Error {
                code: "BAD_REQUEST".into(),
                msg: reason.into(),
            },
            Ok(()) if !is_client_allowed(&envelope.kind) => Response::Error {
                code: "FORBIDDEN_REQUEST".into(),
                msg: "request is not allowed through the user-session agent".into(),
            },
            Ok(()) => {
                let request = enforce_configured_profile(
                    envelope.kind,
                    &configured_profile(status),
                );
                if matches!(request, Request::GameStarted { .. }) {
                    crate::tray::close_owned_launcher_ui();
                }
                match send_request(request) {
                    Ok(response) => {
                        refresh_agent_status(status, &response);
                        response
                    }
                    Err(msg) => Response::Error {
                        code: "SERVICE_UNAVAILABLE".into(),
                        msg,
                    },
                }
            }
        },
        Err(e) => Response::Error {
            code: "BAD_REQUEST".into(),
            msg: format!("invalid IPC frame: {e}"),
        },
    };
    let _ = write_frame(&mut stream, &response);
}

fn configured_profile(status: &Arc<Mutex<AgentStatus>>) -> String {
    let state = status.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if state.profile.trim().is_empty() {
        String::from("balanced")
    } else {
        state.profile.clone()
    }
}

fn enforce_configured_profile(request: Request, profile: &str) -> Request {
    match request {
        Request::GameStarted { exe_hint, .. } => Request::GameStarted {
            exe_hint,
            profile: profile.to_owned(),
        },
        other => other,
    }
}

/// Overlapped client I/O so idle or partial frames cannot keep the agent alive
/// after shutdown has been requested.
struct AgentPipeStream {
    handle: HANDLE,
    event: HANDLE,
    stop: Arc<AtomicBool>,
}

impl AgentPipeStream {
    fn new(handle: HANDLE, stop: Arc<AtomicBool>) -> windows::core::Result<Self> {
        let event = unsafe { CreateEventW(None, true, false, None) }?;
        Ok(Self { handle, event, stop })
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
            Err(error) if error.code() == ERROR_IO_PENDING.into() => {}
            Err(error) => return Err(io::Error::other(format!("agent pipe I/O failed: {error}"))),
        }

        let deadline = Instant::now() + Duration::from_millis(PIPE_IO_TIMEOUT_MS as u64);
        loop {
            if self.stop.load(Ordering::Relaxed) {
                self.cancel_io(overlapped);
                return Err(io::Error::new(io::ErrorKind::Interrupted, "agent stop requested"));
            }
            if unsafe { WaitForSingleObject(self.event, PIPE_STOP_POLL_MS) }.0 == WAIT_OBJECT_0.0 {
                let mut done = 0u32;
                unsafe { GetOverlappedResult(self.handle, overlapped, &mut done, false) }
                    .map_err(|error| {
                        io::Error::other(format!("agent pipe I/O completion failed: {error}"))
                    })?;
                return Ok(done as usize);
            }
            if Instant::now() >= deadline {
                self.cancel_io(overlapped);
                return Err(io::Error::new(io::ErrorKind::TimedOut, "agent pipe I/O timed out"));
            }
        }
    }

    fn cancel_io(&self, overlapped: &OVERLAPPED) {
        unsafe {
            let _ = CancelIoEx(self.handle, Some(overlapped));
            let _ = WaitForSingleObject(self.event, PIPE_IO_TIMEOUT_MS);
        }
        let mut transferred = 0u32;
        unsafe { let _ = GetOverlappedResult(self.handle, overlapped, &mut transferred, false); }
    }
}

impl Drop for AgentPipeStream {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.event); }
    }
}

impl Read for AgentPipeStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.read_bytes(buffer)
    }
}

impl Write for AgentPipeStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.write_bytes(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Requests the user-session agent may relay to the SYSTEM service. Privileged
/// maintenance and mutation requests stay service-only.
fn is_client_allowed(req: &Request) -> bool {
    matches!(
        req,
        Request::GameStarted { .. }
            | Request::Off
            | Request::Status
            | Request::DryRun { .. }
            | Request::GetMetrics
    )
}

fn refresh_agent_status(status: &Arc<Mutex<AgentStatus>>, response: &Response) {
    if let Response::Status {
        active,
        profile,
        game_exe,
        rollback_pending,
        warnings,
        ..
    } = response
    {
        if let Ok(mut state) = status.lock() {
            state.active = *active;
            state.rollback_pending = *rollback_pending;
            state.game_exe = game_exe.clone();
            if let Some(profile) = profile {
                state.profile = profile.clone();
            }
            state.last_note = if *rollback_pending {
                Some("Rollback pending; run guard-cli recover".into())
            } else if !warnings.is_empty() {
                Some(warnings.join("; "))
            } else {
                None
            };
        }
        return;
    }

    if let Ok(snapshot) = send_request(Request::Status) {
        if let Ok(mut state) = status.lock() {
            if let Response::Status {
                active,
                profile,
                game_exe,
                rollback_pending,
                warnings,
                ..
            } = snapshot
            {
                state.active = active;
                state.rollback_pending = rollback_pending;
                state.game_exe = game_exe;
                if let Some(profile) = profile {
                    state.profile = profile;
                }
                state.last_note = if rollback_pending {
                    Some("Rollback pending; run guard-cli recover".into())
                } else if !warnings.is_empty() {
                    Some(warnings.join("; "))
                } else {
                    None
                };
            }
        }
    }
}

fn create_pipe() -> Result<HANDLE, String> {
    let user_sid = current_user_sid()?;
    let sddl: Vec<u16> = OsStr::new(&format!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{user_sid})"))
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(|e| format!("agent pipe SDDL conversion failed: {e}"))?;
    let security = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    let name: Vec<u16> = OsStr::new(AGENT_PIPE_NAME)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            MAX_FRAME_BYTES as u32,
            MAX_FRAME_BYTES as u32,
            0,
            Some(&security as *const _),
        )
    };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
    }
    if pipe == INVALID_HANDLE_VALUE {
        Err("CreateNamedPipeW failed for agent pipe".into())
    } else {
        Ok(pipe)
    }
}

fn current_user_sid() -> Result<String, String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| format!("cannot open current user token: {e}"))?;

    let result = (|| {
        let mut bytes = 0u32;
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut bytes) };
        if bytes == 0 {
            return Err("cannot size current user token information".to_string());
        }
        let words =
            (bytes as usize + std::mem::size_of::<usize>() - 1) / std::mem::size_of::<usize>();
        let mut buffer = vec![0usize; words];
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buffer.as_mut_ptr().cast()),
                bytes,
                &mut bytes,
            )
        }
        .map_err(|e| format!("cannot read current user token information: {e}"))?;

        let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
        let mut sid_text = PWSTR::null();
        unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid_text) }
            .map_err(|e| format!("cannot format current user SID: {e}"))?;
        let sid_result = unsafe {
            let mut length = 0usize;
            while *sid_text.0.add(length) != 0 {
                length += 1;
            }
            String::from_utf16(std::slice::from_raw_parts(sid_text.0, length))
                .map_err(|e| format!("invalid current user SID text: {e}"))
        };
        unsafe {
            let _ = LocalFree(Some(HLOCAL(sid_text.0 as _)));
        }
        sid_result
    })();
    unsafe {
        let _ = CloseHandle(token);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{enforce_configured_profile, is_client_allowed};
    use radial_ipc::Request;

    #[test]
    fn agent_relays_only_user_facing_requests() {
        assert!(is_client_allowed(&Request::Status));
        assert!(is_client_allowed(&Request::GetMetrics));
        assert!(is_client_allowed(&Request::Off));
        assert!(is_client_allowed(&Request::DryRun {
            profile: "balanced".into()
        }));
        assert!(is_client_allowed(&Request::GameStarted {
            exe_hint: "game.exe".into(),
            profile: "balanced".into()
        }));

        assert!(!is_client_allowed(&Request::Recover));
        assert!(!is_client_allowed(&Request::RecoverForceClear));
        assert!(!is_client_allowed(&Request::AddUserProtected {
            exe: "game.exe".into()
        }));
        assert!(!is_client_allowed(&Request::AddUserThrottle {
            exe: "game.exe".into(),
            kbps: 64
        }));
        assert!(!is_client_allowed(&Request::AgentHeartbeat));
    }

    #[test]
    fn launcher_profile_is_overridden_by_the_agent_configuration() {
        let request = Request::GameStarted {
            exe_hint: "game.exe".into(),
            profile: "balanced".into(),
        };
        assert_eq!(
            enforce_configured_profile(request, "aggressive"),
            Request::GameStarted {
                exe_hint: "game.exe".into(),
                profile: "aggressive".into(),
            }
        );
    }
}
