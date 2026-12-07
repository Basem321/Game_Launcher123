//! Safe `NtSuspendProcess` / `NtResumeProcess` wrappers with identity checks.

use super::{query_start_time, HandleGuard};
use radial_core::guard::JournalChange;
use windows::core::{s, w};
use windows::Win32::Foundation::ERROR_INVALID_PARAMETER;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SUSPEND_RESUME,
};

type NtSuspendFn = unsafe extern "system" fn(windows::Win32::Foundation::HANDLE) -> i32;
type NtResumeFn = unsafe extern "system" fn(windows::Win32::Foundation::HANDLE) -> i32;

/// Suspends a pre-verified process by PID + creation timestamp.
pub fn suspend_pid(pid: u32, exe: &str, expected_start_time: u64) -> Result<JournalChange, String> {
    let (suspend_fn, _) = load_nt_functions()?;
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SUSPEND_RESUME,
            false,
            pid,
        )
    }
    .map_err(|e| format!("OpenProcess({pid}) failed: {e}"))?;
    let _guard = HandleGuard(handle);

    let actual_start = query_start_time(handle)
        .ok_or_else(|| format!("GetProcessTimes({pid}) failed before suspend"))?;
    if actual_start != expected_start_time {
        return Err(format!("PID {pid} start_time changed before suspend"));
    }

    let status = unsafe { suspend_fn(handle) };
    if status < 0 {
        return Err(format!(
            "NtSuspendProcess({pid}) returned NTSTATUS 0x{status:08X}"
        ));
    }

    Ok(JournalChange::ProcessSuspended {
        pid,
        exe: exe.into(),
        start_time: expected_start_time,
        action_id: String::new(),
    })
}

/// Resumes a suspended process only if PID creation `start_time` still matches the journal.
pub fn resume_pid(pid: u32, expected_start_time: u64) -> Result<(), String> {
    let (_, resume_fn) = load_nt_functions()?;
    let handle = match unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SUSPEND_RESUME,
            false,
            pid,
        )
    } {
        Ok(handle) => handle,
        // The PID no longer exists, so there is nothing left to resume.
        Err(e) if is_gone_process_error(&e) => return Ok(()),
        // Access denied or another transient failure: keep the journal entry so
        // recovery can retry instead of losing a still-suspended process.
        Err(e) => return Err(format!("OpenProcess({pid}) failed before resume: {e}")),
    };
    let _guard = HandleGuard(handle);

    let Some(actual_start) = query_start_time(handle) else {
        return Err(format!("GetProcessTimes({pid}) failed before resume"));
    };
    if actual_start != expected_start_time {
        // PID was recycled by the OS; never touch the new unrelated process.
        return Ok(());
    }

    let status = unsafe { resume_fn(handle) };
    if status < 0 {
        return Err(format!(
            "NtResumeProcess({pid}) returned NTSTATUS 0x{status:08X}"
        ));
    }
    Ok(())
}

pub(super) fn is_gone_process_error(error: &windows::core::Error) -> bool {
    error.code() == ERROR_INVALID_PARAMETER.into()
}

fn load_nt_functions() -> Result<(NtSuspendFn, NtResumeFn), String> {
    unsafe {
        let ntdll = LoadLibraryW(w!("ntdll.dll"))
            .map_err(|e| format!("LoadLibraryW(ntdll.dll) failed: {e}"))?;
        let s_ptr = GetProcAddress(ntdll, s!("NtSuspendProcess"))
            .ok_or_else(|| String::from("GetProcAddress(NtSuspendProcess) missing"))?;
        let r_ptr = GetProcAddress(ntdll, s!("NtResumeProcess"))
            .ok_or_else(|| String::from("GetProcAddress(NtResumeProcess) missing"))?;
        Ok((
            std::mem::transmute::<unsafe extern "system" fn() -> isize, NtSuspendFn>(s_ptr),
            std::mem::transmute::<unsafe extern "system" fn() -> isize, NtResumeFn>(r_ptr),
        ))
    }
}
