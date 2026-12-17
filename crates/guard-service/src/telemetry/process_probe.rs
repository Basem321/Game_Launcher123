//! Read-only process identity probes used by adaptive telemetry: full image
//! path, creation time, session id, command line, and service PIDs. Only
//! `PROCESS_QUERY_LIMITED_INFORMATION` handles are opened; the game is never
//! touched by name here, and no handle is kept past one tick.

use crate::actuators::process::{query_image_path, query_start_time};
use std::collections::HashSet;
use std::ffi::c_void;
use windows::core::{s, w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::RemoteDesktop::{ProcessIdToSessionId, WTSGetActiveConsoleSessionId};
use windows::Win32::System::Services::{
    CloseServiceHandle, EnumServicesStatusExW, OpenSCManagerW, ENUM_SERVICE_STATUS_PROCESSW,
    SC_ENUM_PROCESS_INFO, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_STATE_ALL,
    SERVICE_WIN32,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// Identity fields required before any adaptive mutation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessIdentity {
    pub full_path: Option<String>,
    pub start_time: Option<u64>,
    pub session_id: Option<u32>,
    pub command_line: Option<String>,
}

/// Queries one process with limited access. Every field fails independently.
pub fn identity(pid: u32) -> ProcessIdentity {
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return ProcessIdentity::default();
    };
    struct Guard(HANDLE);
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let _guard = Guard(handle);
    ProcessIdentity {
        full_path: query_image_path(handle),
        start_time: query_start_time(handle),
        session_id: session_id(pid),
        command_line: query_command_line(handle),
    }
}

/// Windows session id for a PID.
pub fn session_id(pid: u32) -> Option<u32> {
    let mut session = 0u32;
    unsafe { ProcessIdToSessionId(pid, &mut session) }
        .is_ok()
        .then_some(session)
}

/// Session id of the active console user (`u32::MAX` when locked/disconnected).
pub fn active_console_session() -> u32 {
    unsafe { WTSGetActiveConsoleSessionId() }
}

/// PIDs owned by running services, enumerated once per sampler refresh.
pub fn service_pids() -> HashSet<u32> {
    let mut out = HashSet::new();
    let Ok(scm) = (unsafe {
        OpenSCManagerW(
            None,
            None,
            SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE,
        )
    }) else {
        return out;
    };
    struct ScmGuard(windows::Win32::System::Services::SC_HANDLE);
    impl Drop for ScmGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseServiceHandle(self.0);
            }
        }
    }
    let _scm = ScmGuard(scm);

    let mut needed = 0u32;
    let mut returned = 0u32;
    let _ = unsafe {
        EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            None,
            &mut needed,
            &mut returned,
            None,
            PCWSTR::null(),
        )
    };
    if needed == 0 {
        return out;
    }
    let words = (needed as usize).div_ceil(std::mem::size_of::<u64>());
    let mut buffer = vec![0u64; words.max(1)];
    let bytes = unsafe {
        std::slice::from_raw_parts_mut(
            buffer.as_mut_ptr() as *mut u8,
            buffer.len() * std::mem::size_of::<u64>(),
        )
    };
    let mut returned = 0u32;
    let result = unsafe {
        EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            Some(bytes),
            &mut needed,
            &mut returned,
            None,
            PCWSTR::null(),
        )
    };
    if result.is_err() || returned == 0 {
        return out;
    }
    let max_entries = buffer.len() * std::mem::size_of::<u64>()
        / std::mem::size_of::<ENUM_SERVICE_STATUS_PROCESSW>();
    let count = (returned as usize).min(max_entries);
    let entries = unsafe {
        std::slice::from_raw_parts(
            buffer.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
            count,
        )
    };
    for entry in entries {
        let pid = entry.ServiceStatusProcess.dwProcessId;
        if pid != 0 {
            out.insert(pid);
        }
    }
    out
}

/// True only when the command line proves this is a browser's network
/// service process. Never inferred from the executable name alone.
pub fn is_browser_network_service(command_line: Option<&str>) -> bool {
    command_line.is_some_and(|line| {
        line.to_ascii_lowercase()
            .contains("--utility-sub-type=network.mojom.networkservice")
    })
}

type NtQueryInformationProcessFn =
    unsafe extern "system" fn(HANDLE, u32, *mut c_void, u32, *mut u32) -> i32;

const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;
const STATUS_BUFFER_TOO_SMALL: i32 = 0xC000_0023u32 as i32;

fn nt_query_information_process() -> Option<NtQueryInformationProcessFn> {
    static FUNCTION: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    let raw = *FUNCTION.get_or_init(|| unsafe {
        let ntdll = LoadLibraryW(w!("ntdll.dll")).ok()?;
        let pointer = GetProcAddress(ntdll, s!("NtQueryInformationProcess"))?;
        Some(pointer as usize)
    });
    raw.map(|pointer| unsafe { std::mem::transmute::<usize, NtQueryInformationProcessFn>(pointer) })
}

fn query_command_line(handle: HANDLE) -> Option<String> {
    let query = nt_query_information_process()?;
    let mut size = 4096u32;
    let mut buffer = vec![0u64; (size as usize).div_ceil(std::mem::size_of::<u64>())];
    let mut needed = 0u32;
    let mut status = unsafe {
        query(
            handle,
            PROCESS_COMMAND_LINE_INFORMATION,
            buffer.as_mut_ptr() as *mut c_void,
            (buffer.len() * std::mem::size_of::<u64>()) as u32,
            &mut needed,
        )
    };
    if status == STATUS_INFO_LENGTH_MISMATCH || status == STATUS_BUFFER_TOO_SMALL {
        size = needed.clamp(4096, 65_536);
        buffer.resize(size as usize / std::mem::size_of::<u64>() + 1, 0);
        status = unsafe {
            query(
                handle,
                PROCESS_COMMAND_LINE_INFORMATION,
                buffer.as_mut_ptr() as *mut c_void,
                (buffer.len() * std::mem::size_of::<u64>()) as u32,
                &mut needed,
            )
        };
    }
    if status < 0 {
        return None;
    }
    let bytes = unsafe {
        std::slice::from_raw_parts(
            buffer.as_ptr() as *const u8,
            buffer.len() * std::mem::size_of::<u64>(),
        )
    };
    extract_unicode_string_bytes(bytes, bytes.as_ptr() as usize)
}

fn extract_unicode_string_bytes(bytes: &[u8], base_addr: usize) -> Option<String> {
    if bytes.len() < 16 {
        return None;
    }
    // UNICODE_STRING on x64: u16 Length, u16 MaximumLength, 4 bytes padding,
    // then the Buffer pointer. Length is in bytes, not characters.
    let length = usize::from(u16::from_ne_bytes([bytes[0], bytes[1]]));
    let pointer = usize::from_ne_bytes(bytes[8..16].try_into().ok()?);
    if length == 0 || length > 32_768 || !length.is_multiple_of(2) || pointer == 0 {
        return None;
    }
    let buf_end = base_addr.checked_add(bytes.len())?;
    let str_end = pointer.checked_add(length)?;
    if pointer < base_addr.checked_add(16)?
        || str_end > buf_end
        || !pointer.is_multiple_of(std::mem::align_of::<u16>())
    {
        return None;
    }
    let offset = pointer - base_addr;
    let units: Vec<u16> = bytes[offset..offset + length]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&chunk| u16::from_ne_bytes(chunk))
        .collect();
    Some(String::from_utf16_lossy(&units))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_network_service_requires_the_exact_utility_switch() {
        assert!(is_browser_network_service(Some(
            r#""C:\Chrome\chrome.exe" --type=utility --utility-sub-type=network.mojom.NetworkService --lang=en"#
        )));
        assert!(!is_browser_network_service(Some(
            r#""C:\Chrome\chrome.exe" --type=renderer --utility-sub-type=renderer"#
        )));
        assert!(!is_browser_network_service(None));
    }

    #[test]
    fn missing_process_identity_fails_closed() {
        let identity = identity(u32::MAX);
        assert!(identity.full_path.is_none());
        assert!(identity.start_time.is_none());
    }

    #[test]
    fn unicode_string_extraction_rejects_out_of_bounds_and_misaligned_pointers() {
        let mut buf = vec![0u8; 64];
        let base = 0x1000usize;
        // Valid string at offset 16
        let units: Vec<u16> = "ok".encode_utf16().collect();
        buf[0..2].copy_from_slice(&((units.len() * 2) as u16).to_ne_bytes());
        buf[8..16].copy_from_slice(&(base + 16).to_ne_bytes());
        for (i, u) in units.iter().enumerate() {
            buf[16 + i * 2..16 + i * 2 + 2].copy_from_slice(&u.to_ne_bytes());
        }
        assert_eq!(
            extract_unicode_string_bytes(&buf, base).as_deref(),
            Some("ok")
        );

        // Pointer outside buffer must fail closed
        buf[8..16].copy_from_slice(&(base + 128).to_ne_bytes());
        assert_eq!(extract_unicode_string_bytes(&buf, base), None);

        // Misaligned pointer must fail closed
        buf[8..16].copy_from_slice(&(base + 17).to_ne_bytes());
        assert_eq!(extract_unicode_string_bytes(&buf, base), None);

        // Length overflow past buffer end must fail closed
        buf[8..16].copy_from_slice(&(base + 16).to_ne_bytes());
        buf[0..2].copy_from_slice(&(100u16).to_ne_bytes());
        assert_eq!(extract_unicode_string_bytes(&buf, base), None);
    }
}
