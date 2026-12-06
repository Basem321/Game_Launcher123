use radial_ipc::{read_frame, write_frame, Request, RequestEnvelope, Response, AGENT_PIPE_NAME};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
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
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::WaitNamedPipeW;
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, ResetEvent, WaitForSingleObject,
};

const AGENT_PIPE_TIMEOUT: Duration = Duration::from_secs(2);
const PIPE_BUSY_MAX_RETRIES: usize = 3;

/// Sends a Guard request ONLY to `\\.\pipe\RadialGuardAgent` (never directly to `guard-service`).
pub fn send_to_agent(req: Request) -> Result<Response, String> {
    send_to_agent_with_pipe(AGENT_PIPE_NAME, req, AGENT_PIPE_TIMEOUT)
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
            let _ = WaitForSingleObject(self.event, 500);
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
mod tests {
    use super::send_to_agent_with_pipe;
    use radial_ipc::Request;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::time::{Duration, Instant};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };

    #[test]
    fn missing_agent_pipe_fails_promptly() {
        let started = Instant::now();
        let err = send_to_agent_with_pipe(
            r"\\.\pipe\RadialGuardMissingTestPipe",
            Request::Status,
            Duration::from_millis(500),
        )
        .unwrap_err();
        assert!(err.contains("unavailable"), "unexpected error: {err}");
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn stalled_agent_pipe_times_out_within_budget() {
        let pipe_name = format!(r"\\.\pipe\RadialGuardTimeoutTest_{}", std::process::id());
        let wide: Vec<u16> = OsStr::new(&pipe_name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let pipe = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                4096,
                0,
                None,
            )
        };
        assert_ne!(pipe, INVALID_HANDLE_VALUE);
        let pipe_raw = pipe.0 as usize;
        let server = std::thread::spawn(move || {
            let handle = windows::Win32::Foundation::HANDLE(pipe_raw as *mut std::ffi::c_void);
            let _ = match unsafe { ConnectNamedPipe(handle, None) } {
                Ok(()) => true,
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.into() => true,
                Err(_) => false,
            };
            std::thread::sleep(Duration::from_millis(750));
            unsafe {
                let _ = DisconnectNamedPipe(handle);
                let _ = CloseHandle(handle);
            }
        });

        let started = Instant::now();
        let err = send_to_agent_with_pipe(&pipe_name, Request::Status, Duration::from_millis(200))
            .unwrap_err();
        let elapsed = started.elapsed();
        assert!(err.contains("timed out"), "unexpected error: {err}");
        assert!(elapsed < Duration::from_secs(1), "took {elapsed:?}");
        let _ = server.join();
    }
}
