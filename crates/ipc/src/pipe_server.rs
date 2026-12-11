//! Shared Windows Named Pipe server helpers (SDDL DACL, overlapped accept, bounded I/O).

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, LocalFree, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_READ_DATA,
    FILE_SHARE_NONE, FILE_WRITE_DATA, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, SYNCHRONIZE,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, OpenProcessToken, ResetEvent, WaitForMultipleObjects,
    WaitForSingleObject, INFINITE,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

pub use crate::pipe_stream::OverlappedPipeStream;

const WAIT_OBJECT_1: u32 = WAIT_OBJECT_0.0 + 1;
const CREATE_RETRY_DELAY_MS: u32 = 1_000;

/// Explicit access mask (read/write/attrs/control/sync) deliberately omitting
/// `FILE_APPEND_DATA` (pipe-create), `WRITE_DAC`, and `WRITE_OWNER`.
const PIPE_USER_ACCESS_MASK: &str = "0x00120183";
pub fn to_wide(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Strict SID shape check (BUG-038): `S-1-<authority>(-<rid>)*`, decimal only.
pub fn is_valid_sid(sid: &str) -> bool {
    let sid = sid.trim();
    let mut parts = sid.split('-');
    if parts.next() != Some("S") || parts.next() != Some("1") {
        return false;
    }
    let rest: Vec<&str> = parts.collect();
    rest.len() >= 2
        && sid.len() <= 128
        && rest
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 15 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// SDDL: SYSTEM/Admins full; `user_sid` explicit read/write/sync (no pipe-create/DAC/owner).
pub fn build_user_pipe_sddl(user_sid: Option<&str>) -> String {
    match user_sid {
        Some(sid) if is_valid_sid(sid) => format!(
            "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;{PIPE_USER_ACCESS_MASK};;;{})",
            sid.trim()
        ),
        _ => String::from("D:(A;;GA;;;SY)(A;;GA;;;BA)"),
    }
}

pub fn create_overlapped_pipe(
    pipe_name: &str,
    sddl: &str,
    first_instance: bool,
    max_instances: u32,
    max_frame_bytes: u32,
) -> Result<HANDLE, String> {
    let sddl_w = to_wide(sddl);
    let mut psd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_w.as_ptr()),
            SDDL_REVISION_1,
            &mut psd,
            None,
        )
    }
    .map_err(|e| format!("SDDL conversion failed: {e}"))?;

    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: psd.0,
        bInheritHandle: false.into(),
    };
    let name_w = to_wide(pipe_name);
    let mut open_mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first_instance {
        open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name_w.as_ptr()),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            max_instances,
            max_frame_bytes,
            max_frame_bytes,
            0,
            Some(&sa as *const _),
        )
    };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(psd.0)));
    }
    if handle == INVALID_HANDLE_VALUE {
        Err(format!(
            "CreateNamedPipeW({pipe_name}) returned INVALID_HANDLE_VALUE"
        ))
    } else {
        Ok(handle)
    }
}

pub fn connect_overlapped(pipe: HANDLE, pipe_event: HANDLE, stop_event: HANDLE) -> bool {
    let mut ov = OVERLAPPED {
        hEvent: pipe_event,
        ..Default::default()
    };
    unsafe {
        let _ = ResetEvent(pipe_event);
    }
    match unsafe { ConnectNamedPipe(pipe, Some(&mut ov)) } {
        Ok(()) => true,
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.into() => true,
        Err(e) if e.code() == ERROR_IO_PENDING.into() => {
            let handles = [stop_event, pipe_event];
            let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
            if wait.0 == WAIT_OBJECT_0.0 {
                unsafe {
                    let _ = CancelIoEx(pipe, Some(&ov));
                    let _ = WaitForSingleObject(pipe_event, 500);
                }
                return false;
            }
            if wait.0 == WAIT_OBJECT_1 {
                let mut xfer = 0u32;
                unsafe { GetOverlappedResult(pipe, &ov, &mut xfer, false) }.is_ok()
            } else {
                false
            }
        }
        Err(_) => false,
    }
}

/// Runs an overlapped multi-instance Named Pipe accept loop until `stop_event` is signaled.
pub fn run_overlapped_accept_loop<F>(
    pipe_name: &str,
    sddl: &str,
    max_instances: u32,
    max_frame_bytes: u32,
    stop_event: HANDLE,
    mut on_create_error: impl FnMut(&str),
    on_client: F,
) where
    F: Fn(HANDLE, HANDLE) + Send + Sync + 'static,
{
    let Ok(pipe_event) = (unsafe { CreateEventW(None, true, false, None) }) else {
        on_create_error("CreateEventW failed for pipe overlapped");
        return;
    };

    let on_client = Arc::new(on_client);
    let mut first_instance = true;
    let mut clients: Vec<JoinHandle<()>> = Vec::new();
    loop {
        if unsafe { WaitForSingleObject(stop_event, 0) }.0 == WAIT_OBJECT_0.0 {
            break;
        }
        clients.retain(|client| !client.is_finished());
        let pipe = match create_overlapped_pipe(
            pipe_name,
            sddl,
            first_instance,
            max_instances,
            max_frame_bytes,
        ) {
            Ok(handle) => handle,
            Err(error) => {
                on_create_error(&error);
                if unsafe { WaitForSingleObject(stop_event, CREATE_RETRY_DELAY_MS) }.0
                    == WAIT_OBJECT_0.0
                {
                    break;
                }
                continue;
            }
        };
        first_instance = false;

        if connect_overlapped(pipe, pipe_event, stop_event) {
            let handler = Arc::clone(&on_client);
            let pipe_raw = pipe.0 as usize;
            let stop_raw = stop_event.0 as usize;
            clients.push(thread::spawn(move || {
                let pipe_h = HANDLE(pipe_raw as *mut std::ffi::c_void);
                let stop_h = HANDLE(stop_raw as *mut std::ffi::c_void);
                handler(pipe_h, stop_h);
                unsafe {
                    let _ = DisconnectNamedPipe(pipe_h);
                    let _ = CloseHandle(pipe_h);
                }
            }));
        } else {
            unsafe {
                let _ = DisconnectNamedPipe(pipe);
                let _ = CloseHandle(pipe);
            }
        }
    }

    for client in clients {
        let _ = client.join();
    }
    unsafe {
        let _ = CloseHandle(pipe_event);
    }
}

pub fn current_user_sid() -> Result<String, String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| format!("cannot open current user token: {e}"))?;
    let result = (|| {
        let mut bytes = 0u32;
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut bytes) };
        if bytes == 0 {
            return Err("cannot size current user token information".to_string());
        }
        let words = bytes.div_ceil(std::mem::size_of::<usize>() as u32) as usize;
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

/// Opens a Named Pipe client with explicit `FILE_READ_DATA | FILE_WRITE_DATA | SYNCHRONIZE`
/// (matching the server SDDL without `FILE_APPEND_DATA`).
pub fn open_pipe_client(pipe_name: &str) -> io::Result<File> {
    let wide = to_wide(pipe_name);
    let access = FILE_READ_DATA.0 | FILE_WRITE_DATA.0 | SYNCHRONIZE.0;
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            access,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            Default::default(),
            None,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;
    Ok(unsafe { File::from_raw_handle(handle.0 as RawHandle) })
}
