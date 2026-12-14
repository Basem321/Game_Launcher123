//! Overlapped Windows Named Pipe stream with stop-event wakeup and per-operation timeout.

use std::io::{self, Read, Write};
use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows::Win32::System::Threading::{
    CreateEventW, ResetEvent, WaitForMultipleObjects, WaitForSingleObject, INFINITE,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

const WAIT_OBJECT_1: u32 = WAIT_OBJECT_0.0 + 1;

pub struct OverlappedPipeStream {
    handle: HANDLE,
    event: HANDLE,
    stop_event: HANDLE,
    io_timeout_ms: u32,
}

impl OverlappedPipeStream {
    pub fn new(
        handle: HANDLE,
        stop_event: HANDLE,
        io_timeout_ms: u32,
    ) -> windows::core::Result<Self> {
        let event = unsafe { CreateEventW(None, true, false, None) }?;
        Ok(Self {
            handle,
            event,
            stop_event,
            io_timeout_ms,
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
            Err(e) if e.code() == ERROR_IO_PENDING.into() => {}
            Err(e) => return Err(io::Error::other(format!("pipe I/O failed: {e}"))),
        }
        let handles = [self.stop_event, self.event];
        let wait = unsafe { WaitForMultipleObjects(&handles, false, self.io_timeout_ms) };
        if wait.0 == WAIT_OBJECT_0.0 {
            self.cancel_io(overlapped);
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stop requested"));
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
        unsafe {
            let _ = CancelIoEx(self.handle, Some(overlapped));
            // BUG-019: wait for actual completion before the caller can
            // drop the stack OVERLAPPED/buffers/handle. CancelIoEx
            // completion is guaranteed to signal the event (barring a
            // wedged driver), so an unbounded wait here is the safe
            // choice over a use-after-scope.
            let _ = WaitForSingleObject(self.event, INFINITE);
            let mut done = 0u32;
            let _ = GetOverlappedResult(self.handle, overlapped, &mut done, false);
        }
    }
}

impl Drop for OverlappedPipeStream {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

impl Read for OverlappedPipeStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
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
}

impl Write for OverlappedPipeStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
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

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
