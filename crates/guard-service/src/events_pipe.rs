//! Persistent service-to-agent event subscription pipe.

use crate::engine::GuardEngine;
use crate::event_hub::EventHub;
use crate::kernel_process::KernelProcessControl;
use crate::paths::log_msg;
use radial_core::guard::ProtectedList;
use radial_ipc::{read_frame, write_frame, GuardEvent, GuardEventEnvelope, EVENTS_PIPE_NAME, MAX_FRAME_BYTES, PROTOCOL_VERSION};
use std::ffi::OsStr;
use std::fs::File;
use std::mem::ManuallyDrop;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::sync::{Arc, Mutex};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
    PeekNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

pub(crate) fn spawn(
    engine: Arc<Mutex<GuardEngine>>,
    events: EventHub,
    kp_control: KernelProcessControl,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || run(engine, events, kp_control))
}

fn run(engine: Arc<Mutex<GuardEngine>>, events: EventHub, kp_control: KernelProcessControl) {
    let (sid, install_dir, log_path) = {
        let state = engine.lock().unwrap();
        (
            state.cfg.allowed_user_sid.clone(),
            state.cfg.install_dir.clone(),
            state.paths.log_file.clone(),
        )
    };
    let sddl = build_sddl(&sid);

    loop {
        let pipe = match create_pipe(&sddl) {
            Ok(handle) => handle,
            Err(error) => {
                log_msg(&log_path, &format!("Event pipe creation failed: {error}"));
                break;
            }
        };
        let connected = match unsafe { ConnectNamedPipe(pipe, None) } {
            Ok(()) => true,
            Err(error) if error.code() == ERROR_PIPE_CONNECTED.into() => true,
            Err(_) => false,
        };
        if connected {
            serve_client(pipe, &install_dir, &log_path, &events, &kp_control);
            unsafe { let _ = DisconnectNamedPipe(pipe); }
        }
        unsafe { let _ = CloseHandle(pipe); }
    }
}

fn serve_client(
    pipe: HANDLE,
    install_dir: &str,
    log_path: &std::path::Path,
    events: &EventHub,
    kp_control: &KernelProcessControl,
) {
    let mut client_pid = 0u32;
    if unsafe { GetNamedPipeClientProcessId(pipe, &mut client_pid) }.is_err()
        || verify_client_exe(client_pid, install_dir).is_err()
    {
        return;
    }
    let mut file = ManuallyDrop::new(unsafe {
        File::from_raw_handle(pipe.0 as std::os::windows::io::RawHandle)
    });
    let handshake: GuardEventEnvelope = match read_frame(&mut *file) {
        Ok(message) => message,
        Err(error) => {
            log_msg(log_path, &format!("Event pipe handshake failed: {error}"));
            return;
        }
    };
    if handshake.v != PROTOCOL_VERSION {
        log_msg(log_path, "Rejected invalid event pipe protocol version");
        return;
    }
    match handshake.event {
        GuardEvent::SetGuardEnabled { enabled } => {
            kp_control.set_guard_enabled(enabled);
            return;
        }
        GuardEvent::Subscribe => {
            kp_control.set_guard_enabled(true);
        }
        _ => {
            log_msg(log_path, "Rejected invalid event pipe subscription");
            return;
        }
    }

    let (subscription_id, receiver) = events.subscribe();
    kp_control.set_subscribers(events.subscriber_count());
    pump_events(pipe, &mut file, &receiver, events, subscription_id, kp_control);
}

fn pump_events(
    pipe: HANDLE,
    file: &mut ManuallyDrop<File>,
    receiver: &Receiver<GuardEventEnvelope>,
    events: &EventHub,
    subscription_id: u64,
    kp_control: &KernelProcessControl,
) {
    loop {
        match receiver.recv_timeout(Duration::from_millis(250)) {
            Ok(event) if write_frame(&mut **file, &event).is_err() => break,
            Ok(_) | Err(RecvTimeoutError::Timeout) => {
                if unsafe { PeekNamedPipe(pipe, None, 0, None, None, None) }.is_err() {
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    events.unsubscribe(subscription_id);
    kp_control.set_subscribers(events.subscriber_count());
}

fn build_sddl(user_sid: &Option<String>) -> String {
    match user_sid {
        Some(sid) if !sid.trim().is_empty() => {
            format!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{})", sid.trim())
        }
        _ => String::from("D:(A;;GA;;;SY)(A;;GA;;;BA)"),
    }
}

fn create_pipe(sddl: &str) -> Result<HANDLE, String> {
    let sddl_w = to_wide(sddl);
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_w.as_ptr()),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(|error| format!("SDDL conversion failed: {error}"))?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    let name = to_wide(EVENTS_PIPE_NAME);
    let pipe = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            MAX_FRAME_BYTES as u32,
            MAX_FRAME_BYTES as u32,
            0,
            Some(&attributes),
        )
    };
    unsafe { let _ = windows::Win32::Foundation::LocalFree(Some(HLOCAL(descriptor.0))); }
    if pipe == INVALID_HANDLE_VALUE {
        Err("CreateNamedPipeW returned INVALID_HANDLE_VALUE".into())
    } else {
        Ok(pipe)
    }
}

fn verify_client_exe(pid: u32, install_dir: &str) -> Result<(), String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|error| format!("cannot inspect agent PID {pid}: {error}"))?;
    let mut buffer = vec![0u16; 1024];
    let mut length = buffer.len() as u32;
    let result = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    unsafe { let _ = CloseHandle(process); }
    result.map_err(|error| format!("QueryFullProcessImageNameW failed: {error}"))?;
    let client_path = ProtectedList::normalize_path(&String::from_utf16_lossy(&buffer[..length as usize]));
    let mut allowed = ProtectedList::normalize_path(install_dir);
    if !allowed.ends_with('/') {
        allowed.push('/');
    }
    client_path
        .starts_with(&allowed)
        .then_some(())
        .ok_or_else(|| "agent executable is outside the installed RadialGuard directory".into())
}

fn to_wide(value: &str) -> Vec<u16> {
    OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}
