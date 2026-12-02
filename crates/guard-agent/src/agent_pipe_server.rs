//! Local user-session pipe: launcher clients go through the agent, which alone calls the service.

use crate::detector::AgentStatus;
use crate::pipe_client::send_request;
use radial_ipc::{
    read_request_frame, write_frame, Request, Response, AGENT_PIPE_NAME, MAX_FRAME_BYTES,
    PROTOCOL_VERSION,
};
use std::ffi::OsStr;
use std::fs::File;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn spawn(stop: Arc<AtomicBool>, status: Arc<Mutex<AgentStatus>>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            let pipe = match create_pipe() {
                Ok(pipe) => pipe,
                Err(_) => {
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            let connected = match unsafe { ConnectNamedPipe(pipe, None) } {
                Ok(()) => true,
                Err(e) => e.code() == ERROR_PIPE_CONNECTED.into(),
            };
            if connected {
                handle_client(pipe, &status);
                unsafe {
                    let _ = DisconnectNamedPipe(pipe);
                }
            }
            unsafe {
                let _ = CloseHandle(pipe);
            }
        }
    })
}

fn handle_client(pipe: HANDLE, status: &Arc<Mutex<AgentStatus>>) {
    let mut file = std::mem::ManuallyDrop::new(unsafe {
        File::from_raw_handle(pipe.0 as std::os::windows::io::RawHandle)
    });
    let response = match read_request_frame(&mut *file) {
        Ok(envelope) if envelope.v != PROTOCOL_VERSION => Response::Error {
            code: "BAD_VERSION".into(),
            msg: format!("unsupported protocol version {}", envelope.v),
        },
        Ok(envelope) => match envelope.kind.validate() {
            Err(reason) => Response::Error {
                code: "BAD_REQUEST".into(),
                msg: reason.into(),
            },
            Ok(()) => {
                if matches!(envelope.kind, Request::GameStarted { .. }) {
                    crate::tray::close_owned_launcher_ui();
                }
                match send_request(envelope.kind) {
                    Ok(response) => {
                        refresh_agent_status(status, &response);
                        response
                    }
                    Err(msg) => Response::Error {
                        code: "SERVICE_UNAVAILABLE".into(),
                        msg,
                    },
                }
            }
        },
        Err(e) => Response::Error {
            code: "BAD_REQUEST".into(),
            msg: format!("invalid IPC frame: {e}"),
        },
    };
    let _ = write_frame(&mut *file, &response);
}

fn refresh_agent_status(status: &Arc<Mutex<AgentStatus>>, response: &Response) {
    if let Response::Status {
        active,
        profile,
        game_exe,
        rollback_pending,
        warnings,
        ..
    } = response
    {
        if let Ok(mut state) = status.lock() {
            state.active = *active;
            state.rollback_pending = *rollback_pending;
            state.game_exe = game_exe.clone();
            if let Some(profile) = profile {
                state.profile = profile.clone();
            }
            state.last_note = if *rollback_pending {
                Some("Rollback pending; run guard-cli recover".into())
            } else if !warnings.is_empty() {
                Some(warnings.join("; "))
            } else {
                None
            };
        }
        return;
    }

    if let Ok(snapshot) = send_request(Request::Status) {
        if let Ok(mut state) = status.lock() {
            if let Response::Status {
                active,
                profile,
                game_exe,
                rollback_pending,
                warnings,
                ..
            } = snapshot
            {
                state.active = active;
                state.rollback_pending = rollback_pending;
                state.game_exe = game_exe;
                if let Some(profile) = profile {
                    state.profile = profile;
                }
                state.last_note = if rollback_pending {
                    Some("Rollback pending; run guard-cli recover".into())
                } else if !warnings.is_empty() {
                    Some(warnings.join("; "))
                } else {
                    None
                };
            }
        }
    }
}

fn create_pipe() -> Result<HANDLE, String> {
    let user_sid = current_user_sid()?;
    let sddl: Vec<u16> = OsStr::new(&format!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{user_sid})"))
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(|e| format!("agent pipe SDDL conversion failed: {e}"))?;
    let security = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    let name: Vec<u16> = OsStr::new(AGENT_PIPE_NAME)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            MAX_FRAME_BYTES as u32,
            MAX_FRAME_BYTES as u32,
            0,
            Some(&security as *const _),
        )
    };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
    }
    if pipe == INVALID_HANDLE_VALUE {
        Err("CreateNamedPipeW failed for agent pipe".into())
    } else {
        Ok(pipe)
    }
}

fn current_user_sid() -> Result<String, String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|e| format!("cannot open current user token: {e}"))?;

    let result = (|| {
        let mut bytes = 0u32;
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut bytes) };
        if bytes == 0 {
            return Err("cannot size current user token information".to_string());
        }
        let words =
            (bytes as usize + std::mem::size_of::<usize>() - 1) / std::mem::size_of::<usize>();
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
