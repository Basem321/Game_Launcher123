use radial_ipc::{read_frame, write_frame, Request, RequestEnvelope, Response, AGENT_PIPE_NAME};
use std::fs::OpenOptions;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;

/// Sends a Guard request ONLY to `\\.\pipe\RadialGuardAgent` (never directly to `guard-service`).
pub fn send_to_agent(req: Request) -> Result<Response, String> {
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(AGENT_PIPE_NAME)
        .map_err(|e| format!("agent pipe unavailable: {e}"))?;
    write_frame(&mut pipe, &RequestEnvelope::new(req))
        .map_err(|e| format!("agent pipe write failed: {e}"))?;
    read_frame(&mut pipe).map_err(|e| format!("agent pipe read failed: {e}"))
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
