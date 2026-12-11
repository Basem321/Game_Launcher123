//! User-session signals that a LocalSystem service cannot read itself.
//!
//! Core Audio sessions and the foreground window are both scoped to the caller's
//! logon session. `guard-service` runs in session 0, so it always sees none of
//! them; `guard-agent` runs in the interactive session and reports them through
//! `Request::SessionContext`. Everything here is read-only: no handle is opened
//! on a game or anti-cheat process, and no process is ever modified.

use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::Win32::Media::Audio::{
    eConsole, eRender, AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub use crate::MAX_SESSION_PIDS;

/// Idle (0) and the Windows system processes (1-4) are never reported.
pub const MIN_REPORTED_PID: u32 = 4;

/// Keeps only real, non-system PIDs, de-duplicated, in report order.
pub fn sanitize_pids(pids: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::with_capacity(pids.len().min(MAX_SESSION_PIDS));
    for pid in pids {
        if *pid <= MIN_REPORTED_PID || out.contains(pid) {
            continue;
        }
        if out.len() == MAX_SESSION_PIDS {
            break;
        }
        out.push(*pid);
    }
    out
}

/// PIDs holding an active render audio session in this process's session.
///
/// Only `AudioSessionStateActive` counts, matching the service-side probe, so a
/// paused player is not treated as a live call.
///
/// Returns `None` when the probe itself failed (COM init/enumeration
/// errors) — BUG-027: a failed probe must never be reported as a
/// genuine "no active audio" empty report. `Some(vec![])` means the
/// enumeration succeeded and found no active sessions.
pub fn active_audio_pids() -> Option<Vec<u32>> {
    struct ComGuard;
    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return None;
        }
    }
    let _com = ComGuard;
    let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
        (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
    else {
        return None;
    };
    let Ok(device) = (unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }) else {
        return None;
    };
    let Ok(manager): Result<IAudioSessionManager2, _> =
        (unsafe { device.Activate(CLSCTX_ALL, None) })
    else {
        return None;
    };
    let Ok(sessions) = (unsafe { manager.GetSessionEnumerator() }) else {
        return None;
    };
    let Ok(count) = (unsafe { sessions.GetCount() }) else {
        return None;
    };
    let mut pids = Vec::new();
    for index in 0..count {
        let Ok(control) = (unsafe { sessions.GetSession(index) }) else {
            continue;
        };
        let Ok(control) = control.cast::<IAudioSessionControl2>() else {
            continue;
        };
        if unsafe { control.GetState() }.is_ok_and(|state| state == AudioSessionStateActive) {
            if let Ok(pid) = unsafe { control.GetProcessId() } {
                pids.push(pid);
            }
        }
    }
    Some(sanitize_pids(&pids))
}

/// PID that owns the foreground window in this session, if any.
pub fn foreground_pid() -> Option<u32> {
    let window: HWND = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
    }
    (pid > MIN_REPORTED_PID).then_some(pid)
}

/// PID of the calling process, used to keep a report from naming itself.
pub fn current_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

#[cfg(test)]
#[path = "session_context_tests.rs"]
mod tests;
