//! Minimal Named Pipe IPC client for `guard-agent`.
//!
//! Uses overlapped I/O with bounded waits so a hung service cannot wedge the
//! agent's heartbeat or request thread.

use radial_ipc::{read_frame, write_frame, Request, RequestEnvelope, Response, PIPE_NAME};
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_BUSY, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_OVERLAPPED,
    FILE_READ_DATA, FILE_SHARE_NONE, FILE_WRITE_DATA, OPEN_EXISTING, SYNCHRONIZE,
};
use windows::Win32::System::Pipes::WaitNamedPipeW;
use windows::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject, INFINITE};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

const PIPE_IO_TIMEOUT_MS: u32 = 5_000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

pub fn send_request(req: Request) -> Result<Response, String> {
    let mut pipe = ServicePipe::open()?;
    let env = RequestEnvelope::new(req);
    write_frame(&mut pipe, &env).map_err(|e| format!("IPC write failed: {e}"))?;
    read_frame::<_, Response>(&mut pipe).map_err(|e| format!("IPC read failed: {e}"))
}

/// Keeps the service informed that the user-session agent is connected.
pub fn spawn_heartbeat(stop: Arc<AtomicBool>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let _ = send_request(Request::AgentHeartbeat);
            for _ in 0..10 {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                thread::sleep(Duration::from_secs(1));
            }
        }
    })
}

struct ServicePipe {
    handle: HANDLE,
    event: HANDLE,
}

impl ServicePipe {
    fn open() -> Result<Self, String> {
        let name: Vec<u16> = OsStr::new(PIPE_NAME)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let deadline = Instant::now() + CONNECT_TIMEOUT;
        loop {
            let open = unsafe {
                CreateFileW(
                    PCWSTR(name.as_ptr()),
                    FILE_READ_DATA.0 | FILE_WRITE_DATA.0 | SYNCHRONIZE.0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(FILE_FLAG_OVERLAPPED.0),
                    None,
                )
            };
            match open {
                Ok(handle) => {
                    // BUG-022: close the pipe handle if event creation
                    // fails — the previous `?` leaked it on every retry.
                    let event = match unsafe { CreateEventW(None, true, false, None) } {
                        Ok(event) => event,
                        Err(e) => {
                            unsafe {
                                let _ = CloseHandle(handle);
                            }
                            return Err(format!("CreateEventW failed: {e}"));
                        }
                    };
                    return Ok(Self { handle, event });
                }
                Err(e) if e.code() == ERROR_PIPE_BUSY.into() && Instant::now() < deadline => {
                    let _ = unsafe { WaitNamedPipeW(PCWSTR(name.as_ptr()), 200) };
                }
                Err(e) => return Err(format!("Failed to open {PIPE_NAME}: {e}")),
            }
        }
    }

    fn read_bytes(&self, buffer: &mut [u8]) -> io::Result<usize> {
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
        unsafe {
            let _ = ResetEvent(self.event);
        }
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

        let wait = unsafe { WaitForSingleObject(self.event, PIPE_IO_TIMEOUT_MS) };
        if wait.0 == WAIT_OBJECT_0.0 {
            let mut done = 0u32;
            unsafe { GetOverlappedResult(self.handle, overlapped, &mut done, false) }
                .map_err(|e| io::Error::other(format!("pipe I/O completion failed: {e}")))?;
            return Ok(done as usize);
        }

        unsafe {
            let _ = CancelIoEx(self.handle, Some(overlapped));
        }
        // BUG-019: completion must be observed before the caller's
        // stack OVERLAPPED/buffers are released (see ipc pipe_stream).
        unsafe {
            let _ = WaitForSingleObject(self.event, INFINITE);
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "pipe I/O timed out",
        ))
    }
}

impl Drop for ServicePipe {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
            let _ = CloseHandle(self.event);
        }
    }
}

impl Read for ServicePipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.read_bytes(buffer)
    }
}

impl Write for ServicePipe {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.write_bytes(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
