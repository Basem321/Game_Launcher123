//! Persistent service-to-agent event subscription pipe.
//!
//! Privacy & privilege boundary: `guard-service` must never call `OpenProcess` on
//! user/game processes, and Kernel-Process ETW records do not carry session IDs in
//! `payload.rs`. Event confidentiality is enforced via the pipe SDDL (`allowed_user_sid`
//! only), `verify_client_exe(install_dir)`, and forwarding only minimal lifecycle fields
//! (`pid`, `parent_pid`, `image_path`, `exe_name`, `start_time`).

use crate::engine::GuardEngine;
use crate::event_hub::EventHub;
use crate::kernel_process::KernelProcessControl;
use crate::paths::log_msg;
use radial_core::guard::ProtectedList;
use radial_ipc::pipe_server::{
    build_user_pipe_sddl, run_overlapped_accept_loop, OverlappedPipeStream,
};
use radial_ipc::{
    read_frame, write_frame, GuardEvent, GuardEventEnvelope, EVENTS_PIPE_NAME, MAX_FRAME_BYTES,
    PROTOCOL_VERSION,
};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, PeekNamedPipe};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

const EVENT_PIPE_MAX_INSTANCES: u32 = 16;
const EVENT_PIPE_IO_TIMEOUT_MS: u32 = 5_000;

pub(crate) fn spawn(
    engine: Arc<Mutex<GuardEngine>>,
    events: EventHub,
    kp_control: KernelProcessControl,
    stop_event: HANDLE,
) -> std::thread::JoinHandle<()> {
    let stop_raw = stop_event.0 as usize;
    std::thread::spawn(move || run(engine, events, kp_control, HANDLE(stop_raw as *mut _)))
}

fn run(
    engine: Arc<Mutex<GuardEngine>>,
    events: EventHub,
    kp_control: KernelProcessControl,
    stop_event: HANDLE,
) {
    let (sid, install_dir, log_path) = {
        let state = engine.lock().unwrap();
        (
            state.cfg.allowed_user_sid.clone(),
            state.cfg.install_dir.clone(),
            state.paths.log_file.clone(),
        )
    };
    let sddl = build_user_pipe_sddl(sid.as_deref());
    let err_log = log_path.clone();

    run_overlapped_accept_loop(
        EVENTS_PIPE_NAME,
        &sddl,
        EVENT_PIPE_MAX_INSTANCES,
        MAX_FRAME_BYTES as u32,
        stop_event,
        move |err| log_msg(&err_log, &format!("Event pipe error: {err}; retrying")),
        move |pipe, stop| serve_client(pipe, stop, &install_dir, &log_path, &events, &kp_control),
    );
}

fn serve_client(
    pipe: HANDLE,
    stop_event: HANDLE,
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
    let Ok(mut stream) = OverlappedPipeStream::new(pipe, stop_event, EVENT_PIPE_IO_TIMEOUT_MS)
    else {
        log_msg(log_path, "CreateEventW failed for event pipe client");
        return;
    };
    let handshake: GuardEventEnvelope = match read_frame(&mut stream) {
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
    pump_events(
        pipe,
        stop_event,
        &mut stream,
        &receiver,
        events,
        subscription_id,
        kp_control,
    );
}

fn pump_events(
    pipe: HANDLE,
    stop_event: HANDLE,
    stream: &mut OverlappedPipeStream,
    receiver: &Receiver<GuardEventEnvelope>,
    events: &EventHub,
    subscription_id: u64,
    kp_control: &KernelProcessControl,
) {
    loop {
        if unsafe { WaitForSingleObject(stop_event, 0) }.0 == WAIT_OBJECT_0.0 {
            break;
        }
        match receiver.recv_timeout(Duration::from_millis(250)) {
            Ok(event) if write_frame(stream, &event).is_err() => break,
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
    unsafe {
        let _ = CloseHandle(process);
    }
    result.map_err(|error| format!("QueryFullProcessImageNameW failed: {error}"))?;
    let client_path =
        ProtectedList::normalize_path(&String::from_utf16_lossy(&buffer[..length as usize]));
    let mut allowed = ProtectedList::normalize_path(install_dir);
    if !allowed.ends_with('/') {
        allowed.push('/');
    }
    client_path
        .starts_with(&allowed)
        .then_some(())
        .ok_or_else(|| "agent executable is outside the installed RadialGuard directory".into())
}
