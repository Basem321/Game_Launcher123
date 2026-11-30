//! Named Pipe server with SDDL SID DACL, overlapped stop wakeup, and client path validation.

use crate::engine::GuardEngine;
use crate::paths::log_msg;
use radial_core::guard::ProtectedList;
use radial_ipc::{read_request_frame, write_frame, PIPE_NAME, PROTOCOL_VERSION, Response, MAX_FRAME_BYTES};
use std::ffi::OsStr;
use std::fs::File;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::sync::{Arc, Mutex};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
    LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, OpenProcess, QueryFullProcessImageNameW, WaitForMultipleObjects, INFINITE,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

const WAIT_OBJECT_1: u32 = WAIT_OBJECT_0.0 + 1;

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Runs the blocking Named Pipe accept loop until `stop_event` is signaled.
pub fn run_pipe_loop(engine: Arc<Mutex<GuardEngine>>, stop_event: HANDLE) {
    let sddl = build_sddl(&engine.lock().unwrap().cfg.allowed_user_sid);
    let log_path = engine.lock().unwrap().paths.log_file.clone();

    let Ok(pipe_event) = (unsafe { CreateEventW(None, true, false, None) }) else {
        log_msg(&log_path, "CreateEventW failed for pipe overlapped");
        return;
    };

    loop {
        let pipe = match create_server_pipe(&sddl) {
            Ok(h) => h,
            Err(e) => {
                log_msg(&log_path, &format!("CreateNamedPipeW failed: {e}"));
                break;
            }
        };

        let mut ov = OVERLAPPED {
            hEvent: pipe_event,
            ..Default::default()
        };
        let connect_res = unsafe { ConnectNamedPipe(pipe, Some(&mut ov)) };
        let connected = match connect_res {
            Ok(()) => true,
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.into() => true,
            Err(e) if e.code() == ERROR_IO_PENDING.into() => {
                let handles = [stop_event, pipe_event];
                let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                if wait.0 == WAIT_OBJECT_0.0 {
                    unsafe { let _ = CloseHandle(pipe); }
                    break;
                }
                if wait.0 == WAIT_OBJECT_1 {
                    let mut xfer = 0u32;
                    unsafe { GetOverlappedResult(pipe, &ov, &mut xfer, false) }.is_ok()
                } else {
                    false
                }
            }
            Err(_) => false,
        };

        if connected {
            handle_client(pipe, &engine);
            unsafe { let _ = DisconnectNamedPipe(pipe); }
        }
        unsafe { let _ = CloseHandle(pipe); }
    }

    unsafe { let _ = CloseHandle(pipe_event); }
}

fn handle_client(pipe: HANDLE, engine: &Arc<Mutex<GuardEngine>>) {
    let (install_dir, log_path) = {
        let guard = engine.lock().unwrap();
        (guard.cfg.install_dir.clone(), guard.paths.log_file.clone())
    };

    let mut client_pid: u32 = 0;
    if unsafe { GetNamedPipeClientProcessId(pipe, &mut client_pid) }.is_err() {
        return;
    }

    // Wrap duplicated/borrowed handle safely via ManuallyDrop so closing stays with pipe owner.
    let mut file = std::mem::ManuallyDrop::new(unsafe {
        File::from_raw_handle(pipe.0 as std::os::windows::io::RawHandle)
    });

    if let Err(reason) = verify_client_exe(client_pid, &install_dir) {
        log_msg(&log_path, &format!("Rejected IPC client PID {client_pid}: {reason}"));
        let _ = write_frame(
            &mut *file,
            &Response::Error {
                code: "UNAUTHORIZED_CLIENT".into(),
                msg: reason,
            },
        );
        return;
    }

    loop {
        let env = match read_request_frame(&mut *file) {
            Ok(env) => env,
            Err(error) => {
                if error.kind() != std::io::ErrorKind::UnexpectedEof {
                    let _ = write_frame(
                        &mut *file,
                        &Response::Error {
                            code: "BAD_REQUEST".into(),
                            msg: error.to_string(),
                        },
                    );
                }
                break;
            }
        };
        let resp = if env.v != PROTOCOL_VERSION {
            Response::Error {
                code: "BAD_VERSION".into(),
                msg: format!("unsupported protocol version {}", env.v),
            }
        } else if let Err(reason) = env.kind.validate() {
            Response::Error {
                code: "BAD_REQUEST".into(),
                msg: reason.into(),
            }
        } else {
            engine.lock().unwrap().handle(env.kind)
        };
        if write_frame(&mut *file, &resp).is_err() {
            break;
        }
    }
}

fn verify_client_exe(pid: u32, install_dir: &str) -> Result<(), String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| format!("cannot inspect client PID {pid}: {e}"))?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
    };
    unsafe { let _ = CloseHandle(handle); }
    ok.map_err(|e| format!("QueryFullProcessImageNameW failed: {e}"))?;

    let client_path = ProtectedList::normalize_path(&String::from_utf16_lossy(&buf[..len as usize]));
    let mut allowed_dir = ProtectedList::normalize_path(install_dir);
    if !allowed_dir.ends_with('/') {
        allowed_dir.push('/');
    }
    if client_path.starts_with(&allowed_dir) {
        Ok(())
    } else {
        Err("client executable is outside installed RadialGuard directory".into())
    }
}

fn build_sddl(user_sid: &Option<String>) -> String {
    match user_sid {
        Some(sid) if !sid.trim().is_empty() => {
            format!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{})", sid.trim())
        }
        _ => String::from("D:(A;;GA;;;SY)(A;;GA;;;BA)"),
    }
}

fn create_server_pipe(sddl: &str) -> Result<HANDLE, String> {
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

    let name_w = to_wide(PIPE_NAME);
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name_w.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            MAX_FRAME_BYTES as u32,
            MAX_FRAME_BYTES as u32,
            0,
            Some(&sa as *const _),
        )
    };
    unsafe { let _ = LocalFree(Some(HLOCAL(psd.0))); }

    if handle == INVALID_HANDLE_VALUE {
        Err("CreateNamedPipeW returned INVALID_HANDLE_VALUE".into())
    } else {
        Ok(handle)
    }
}
