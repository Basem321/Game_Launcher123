use radial_ipc::{read_frame, write_frame, Request, RequestEnvelope, Response, AGENT_PIPE_NAME};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_IO_PENDING, ERROR_PIPE_BUSY, HANDLE,
    WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_READ_DATA, FILE_SHARE_NONE,
    FILE_WRITE_DATA, OPEN_EXISTING, SYNCHRONIZE,
};
use windows::Win32::System::Pipes::WaitNamedPipeW;
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, ResetEvent, WaitForSingleObject, INFINITE,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

const AGENT_PIPE_TIMEOUT: Duration = Duration::from_secs(10);
const PIPE_BUSY_MAX_RETRIES: usize = 3;
const AGENT_SPAWN_RETRY_BUDGET: Duration = Duration::from_secs(30);
const AGENT_SPAWN_POLL: Duration = Duration::from_millis(200);

/// Sends a Guard request ONLY to `\\.\pipe\RadialGuardAgent` (never directly to `guard-service`).
/// If the agent is not running yet, spawn `guard-agent.exe` (beside this
/// executable, else the install dir) and retry until it comes up, so Start
/// Guard works from inside the app. The agent is single-instance (boot
/// mutex), so a redundant spawn just exits.
pub fn send_to_agent(req: Request) -> Result<Response, String> {
    match send_to_agent_with_pipe(AGENT_PIPE_NAME, req.clone(), AGENT_PIPE_TIMEOUT) {
        Ok(response) => Ok(response),
        Err(err) if agent_pipe_error(&err) => {
            // Pipe missing or broken while the agent boots/restarts:
            // spawn if needed and retry until the deadline. Only a
            // missing pipe with nothing to spawn fails immediately.
            let spawned = try_spawn_agent();
            if !spawned && err.starts_with("agent pipe unavailable") {
                return Err(err);
            }
            let deadline = Instant::now() + AGENT_SPAWN_RETRY_BUDGET;
            loop {
                match send_to_agent_with_pipe(AGENT_PIPE_NAME, req.clone(), AGENT_PIPE_TIMEOUT) {
                    Ok(response) => return Ok(response),
                    Err(retry_err) => {
                        if Instant::now() >= deadline {
                            return Err(retry_err);
                        }
                        std::thread::sleep(AGENT_SPAWN_POLL);
                    }
                }
            }
        }
        Err(err) => Err(err),
    }
}

fn agent_pipe_error(err: &str) -> bool {
    err.starts_with("agent pipe")
}
fn agent_exe_candidates() -> Vec<PathBuf> {
    let local = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("guard-agent.exe")));
    let installed = std::env::var_os("ProgramFiles").map(|dir| {
        PathBuf::from(dir)
            .join("RadialGuard")
            .join("guard-agent.exe")
    });
    // A stage/build UI beside an installed service must spawn the installed
    // agent: the service rejects agents outside its install directory and
    // the agent is single-instance, so a stray stage agent would block it.
    match (local, installed) {
        (Some(local), Some(installed)) if local != installed => vec![installed, local],
        (Some(local), Some(_)) => vec![local],
        (local, installed) => local.into_iter().chain(installed).collect(),
    }
}
fn try_spawn_agent() -> bool {
    let Some(candidate) = agent_exe_candidates().into_iter().find(|c| c.is_file()) else {
        return false;
    };
    Command::new(&candidate)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}
fn send_to_agent_with_pipe(
    pipe_name: &str,
    req: Request,
    timeout: Duration,
) -> Result<Response, String> {
    let deadline = Instant::now() + timeout;
    let handle = open_pipe_with_retry(pipe_name, deadline)?;
    let mut stream = OverlappedClientPipe::new(handle, deadline)
        .map_err(|e| format!("agent pipe event failed: {e}"))?;
    write_frame(&mut stream, &RequestEnvelope::new(req))
        .map_err(|e| format!("agent pipe write failed: {e}"))?;
    read_frame(&mut stream).map_err(|e| format!("agent pipe read failed: {e}"))
}

fn open_pipe_with_retry(pipe_name: &str, deadline: Instant) -> Result<HANDLE, String> {
    let wide: Vec<u16> = OsStr::new(pipe_name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    for attempt in 0..=PIPE_BUSY_MAX_RETRIES {
        let opened = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                FILE_READ_DATA.0 | FILE_WRITE_DATA.0 | SYNCHRONIZE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )
        };
        match opened {
            Ok(handle) => return Ok(handle),
            Err(err) if err.code() == ERROR_PIPE_BUSY.into() && attempt < PIPE_BUSY_MAX_RETRIES => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err("agent pipe timed out while busy".into());
                }
                let wait_ms = remaining.as_millis().min(150) as u32;
                unsafe {
                    let _ = WaitNamedPipeW(PCWSTR(wide.as_ptr()), wait_ms);
                }
                std::thread::sleep(Duration::from_millis(40).min(remaining));
            }
            Err(err) => return Err(format!("agent pipe unavailable: {err}")),
        }
    }
    Err("agent pipe unavailable: pipe busy".into())
}

struct OverlappedClientPipe {
    handle: HANDLE,
    event: HANDLE,
    deadline: Instant,
}

impl OverlappedClientPipe {
    fn new(handle: HANDLE, deadline: Instant) -> windows::core::Result<Self> {
        let event = match unsafe { CreateEventW(None, true, false, None) } {
            Ok(event) => event,
            Err(err) => {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(err);
            }
        };
        Ok(Self {
            handle,
            event,
            deadline,
        })
    }

    fn complete_io(
        &self,
        started: windows::core::Result<()>,
        overlapped: &mut OVERLAPPED,
        transferred: u32,
    ) -> io::Result<usize> {
        match started {
            Ok(()) => return Ok(transferred as usize),
            Err(err) if err.code() == ERROR_IO_PENDING.into() => {}
            Err(err) => return Err(io::Error::other(format!("pipe I/O failed: {err}"))),
        }
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            self.cancel_io(overlapped);
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "agent pipe I/O timed out",
            ));
        }
        let wait_ms = remaining.as_millis().min(u32::MAX as u128) as u32;
        if unsafe { WaitForSingleObject(self.event, wait_ms) }.0 == WAIT_OBJECT_0.0 {
            let mut done = 0u32;
            unsafe { GetOverlappedResult(self.handle, overlapped, &mut done, false) }
                .map_err(|err| io::Error::other(format!("pipe I/O completion failed: {err}")))?;
            Ok(done as usize)
        } else {
            self.cancel_io(overlapped);
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "agent pipe I/O timed out",
            ))
        }
    }

    fn cancel_io(&self, overlapped: &OVERLAPPED) {
        unsafe {
            let _ = CancelIoEx(self.handle, Some(overlapped));
            // BUG-019: observe completion before buffers/handle release.
            let _ = WaitForSingleObject(self.event, INFINITE);
            let mut done = 0u32;
            let _ = GetOverlappedResult(self.handle, overlapped, &mut done, false);
        }
    }
}

impl Drop for OverlappedClientPipe {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.event);
            let _ = CloseHandle(self.handle);
        }
    }
}

impl Read for OverlappedClientPipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut overlapped = OVERLAPPED {
            hEvent: self.event,
            ..Default::default()
        };
        let mut transferred = 0u32;
        unsafe {
            let _ = ResetEvent(self.event);
        }
        let started = unsafe {
            ReadFile(
                self.handle,
                Some(buf),
                Some(&mut transferred),
                Some(&mut overlapped),
            )
        };
        self.complete_io(started, &mut overlapped, transferred)
    }
}

impl Write for OverlappedClientPipe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut overlapped = OVERLAPPED {
            hEvent: self.event,
            ..Default::default()
        };
        let mut transferred = 0u32;
        unsafe {
            let _ = ResetEvent(self.event);
        }
        let started = unsafe {
            WriteFile(
                self.handle,
                Some(buf),
                Some(&mut transferred),
                Some(&mut overlapped),
            )
        };
        self.complete_io(started, &mut overlapped, transferred)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    pub fn try_acquire() -> Option<Self> {
        let handle =
            unsafe { CreateMutexW(None, false, w!("Local\\RadialLauncherUiMutex")) }.ok()?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = CloseHandle(handle);
            }
            None
        } else {
            Some(Self { handle })
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
#[path = "agent_bridge_tests.rs"]
mod tests;
