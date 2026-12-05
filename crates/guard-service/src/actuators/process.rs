//! Process tree discovery and safe NtSuspendProcess / NtResumeProcess actuator.
//! Never opens handles on the active game process, its child tree, or anti-cheat processes.

use radial_core::guard::{JournalChange, ProtectedContext, ProtectedList};
use std::collections::{HashMap, HashSet, VecDeque};
use windows::core::{s, w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTSGetActiveConsoleSessionId,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SUSPEND_RESUME,
};

type NtSuspendFn = unsafe extern "system" fn(HANDLE) -> i32;
type NtResumeFn = unsafe extern "system" fn(HANDLE) -> i32;

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe { let _ = CloseHandle(self.0); }
        }
    }
}

/// Snapshot entry from ToolHelp (collected without opening handles on any target process).
#[derive(Debug, Clone)]
pub struct ProcEntry {
    pub pid: u32,
    pub parent_pid: u32,
    pub exe: String,
}

/// Lists all running processes via `CreateToolhelp32Snapshot` without opening process handles.
pub fn snapshot_processes() -> Result<Vec<ProcEntry>, String> {
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
        .map_err(|e| format!("CreateToolhelp32Snapshot failed: {e}"))?;
    let _snap = HandleGuard(snap);

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    if unsafe { Process32FirstW(snap, &mut entry) }.is_err() {
        return Ok(out);
    }
    loop {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
        out.push(ProcEntry {
            pid: entry.th32ProcessID,
            parent_pid: entry.th32ParentProcessID,
            exe,
        });
        if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
            break;
        }
    }
    Ok(out)
}

/// Resolves a PID's full image path with query-limited access only.
pub fn process_image_path(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let _guard = HandleGuard(handle);
    query_image_path(handle)
}

/// Selects the most likely active game PID for an executable name. Windows
/// allocates increasing PIDs, so the highest match is the newest instance.
pub fn find_game_pid(exe: &str, procs: &[ProcEntry]) -> Option<u32> {
    let want = ProtectedList::normalize_name(exe);
    procs
        .iter()
        .filter(|entry| ProtectedList::normalize_name(&entry.exe) == want)
        .map(|entry| entry.pid)
        .max()
}

/// Computes `root_pid` plus all descendant child PIDs from a ToolHelp snapshot (zero handles).
pub fn collect_process_tree(root_pid: u32, procs: &[ProcEntry]) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for p in procs {
        children.entry(p.parent_pid).or_default().push(p.pid);
    }
    let mut seen = HashSet::new();
    let mut queue = VecDeque::new();
    seen.insert(root_pid);
    queue.push_back(root_pid);
    let mut tree = Vec::new();
    while let Some(pid) = queue.pop_front() {
        tree.push(pid);
        if let Some(kids) = children.get(&pid) {
            for &kid in kids {
                if seen.insert(kid) {
                    queue.push_back(kid);
                }
            }
        }
    }
    tree
}

/// Returns candidate `(pid, start_time)` pairs for an allowlisted `SuspendApp` executable.
/// Verifies Deny List, game tree, and full image path before recording start time.
pub fn find_suspend_candidates(
    target_exe: &str,
    procs: &[ProcEntry],
    pctx: &ProtectedContext,
) -> Vec<(u32, u64)> {
    let want = ProtectedList::normalize_name(target_exe);
    let active_session = unsafe { WTSGetActiveConsoleSessionId() };
    let mut out = Vec::new();
    for p in procs {
        if ProtectedList::normalize_name(&p.exe) != want {
            continue;
        }
        if ProtectedList::is_protected_exe(&p.exe, None, Some(p.pid), pctx) {
            continue;
        }
        if !is_in_active_console_session(p.pid, active_session) {
            continue;
        }
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p.pid) }) else {
            continue;
        };
        let _guard = HandleGuard(handle);
        let Some(full_path) = query_image_path(handle) else {
            continue;
        };
        if !is_expected_suspend_path(&p.exe, &full_path) {
            continue;
        }
        if ProtectedList::is_protected_exe(&p.exe, Some(&full_path), Some(p.pid), pctx) {
            continue;
        }
        if let Some(start_time) = query_start_time(handle) {
            out.push((p.pid, start_time));
        }
    }
    out
}

fn is_in_active_console_session(pid: u32, active_session: u32) -> bool {
    if active_session == u32::MAX {
        return true;
    }
    let mut session = 0u32;
    unsafe { ProcessIdToSessionId(pid, &mut session) }.is_ok() && session == active_session
}

/// Rejects same-named binaries outside their vendor's known install layout.
fn is_expected_suspend_path(exe: &str, full_path: &str) -> bool {
    let stem = ProtectedList::normalize_name(exe);
    let path = ProtectedList::normalize_path(full_path);
    match stem.as_str() {
        "onedrive" => {
            path.ends_with("/microsoft/onedrive/onedrive.exe")
                || path.ends_with("/program files/microsoft onedrive/onedrive.exe")
                || path.ends_with("/program files (x86)/microsoft onedrive/onedrive.exe")
        }
        "dropbox" => {
            path.ends_with("/dropbox/dropbox.exe")
                || path.ends_with("/dropbox/client/dropbox.exe")
        }
        "googledrivefs" => path.contains("/google/drive file stream/"),
        "microsoftedgeupdate" => path.contains("/microsoft/edgeupdate/"),
        "googleupdate" => path.contains("/google/update/"),
        "adobeupdateservice" | "ccxprocess" => path.contains("/adobe/"),
        _ => false,
    }
}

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
        return Err(format!("NtSuspendProcess({pid}) returned NTSTATUS 0x{status:08X}"));
    }

    Ok(JournalChange::ProcessSuspended {
        pid,
        exe: exe.into(),
        start_time: expected_start_time,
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
        return Err(format!("NtResumeProcess({pid}) returned NTSTATUS 0x{status:08X}"));
    }
    Ok(())
}

fn is_gone_process_error(error: &windows::core::Error) -> bool {
    error.code() == ERROR_INVALID_PARAMETER.into()
}

fn query_image_path(handle: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
    };
    if ok.is_ok() && len > 0 {
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    } else {
        None
    }
}

fn query_start_time(handle: HANDLE) -> Option<u64> {
    let mut create = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let ok = unsafe { GetProcessTimes(handle, &mut create, &mut exit, &mut kernel, &mut user) };
    if ok.is_ok() {
        Some(((create.dwHighDateTime as u64) << 32) | (create.dwLowDateTime as u64))
    } else {
        None
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_game_pid_normalizes_names_and_prefers_the_newest_instance() {
        let procs = vec![
            ProcEntry { pid: 100, parent_pid: 1, exe: "Game.exe".into() },
            ProcEntry { pid: 200, parent_pid: 1, exe: "game.exe".into() },
            ProcEntry { pid: 300, parent_pid: 1, exe: "other.exe".into() },
        ];
        assert_eq!(find_game_pid("GAME.EXE", &procs), Some(200));
        assert_eq!(find_game_pid("missing.exe", &procs), None);
    }

    #[test]
    fn suspend_paths_accept_only_vendor_layouts() {
        assert!(is_expected_suspend_path(
            "OneDrive.exe",
            r"C:\Users\me\AppData\Local\Microsoft\OneDrive\OneDrive.exe"
        ));
        assert!(is_expected_suspend_path(
            "Dropbox.exe",
            r"C:\Program Files (x86)\Dropbox\Client\Dropbox.exe"
        ));
        assert!(is_expected_suspend_path(
            "GoogleDriveFS.exe",
            r"C:\Program Files\Google\Drive File Stream\105.0\GoogleDriveFS.exe"
        ));
        assert!(is_expected_suspend_path(
            "MicrosoftEdgeUpdate.exe",
            r"C:\Program Files (x86)\Microsoft\EdgeUpdate\MicrosoftEdgeUpdate.exe"
        ));
        assert!(is_expected_suspend_path(
            "AdobeUpdateService.exe",
            r"C:\Program Files (x86)\Common Files\Adobe\AdobeUpdateService.exe"
        ));
    }

    #[test]
    fn suspend_paths_reject_lookalikes_and_unknown_executables() {
        // Same file name from an unrelated folder must not be suspended.
        assert!(!is_expected_suspend_path(
            "Dropbox.exe",
            r"C:\Games\Dropbox.exe"
        ));
        assert!(!is_expected_suspend_path(
            "OneDrive.exe",
            r"C:\Temp\OneDrive\OneDrive.exe"
        ));
        assert!(!is_expected_suspend_path(
            "GoogleDriveFS.exe",
            r"C:\Program Files\Google\Chrome\GoogleDriveFS.exe"
        ));
        // Executables outside the allowlisted suspend set are always rejected.
        assert!(!is_expected_suspend_path(
            "explorer.exe",
            r"C:\Windows\explorer.exe"
        ));
    }

    #[test]
    fn only_missing_pid_is_treated_as_already_gone() {
        let gone = windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(
            ERROR_INVALID_PARAMETER.0,
        ));
        assert!(is_gone_process_error(&gone));

        let denied = windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(
            windows::Win32::Foundation::ERROR_ACCESS_DENIED.0,
        ));
        assert!(!is_gone_process_error(&denied));
    }
}
