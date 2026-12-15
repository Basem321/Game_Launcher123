//! Local user-session pipe: launcher clients go through the agent, which alone calls the service.

use crate::detector::AgentStatus;
use crate::pipe_client::send_request;
use radial_ipc::pipe_server::{
    build_user_pipe_sddl, connect_overlapped, create_overlapped_pipe, current_user_sid,
    OverlappedPipeStream,
};
use radial_ipc::{
    read_request_frame, write_frame, Request, Response, AGENT_PIPE_NAME, MAX_FRAME_BYTES,
    PROTOCOL_VERSION,
};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Pipes::DisconnectNamedPipe;
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

const PIPE_IO_TIMEOUT_MS: u32 = 5_000;

pub fn spawn(stop: Arc<AtomicBool>, status: Arc<Mutex<AgentStatus>>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        // BUG-045: startup failures are recorded in the visible agent
        // status instead of vanishing silently.
        let note_failure = |msg: &str| {
            eprintln!("guard-agent pipe server: {msg}");
            if let Ok(mut state) = status.lock() {
                state.last_note = Some(format!("Agent pipe unavailable: {msg}"));
            }
        };
        let Ok(user_sid) = current_user_sid() else {
            note_failure("cannot determine current user SID");
            return;
        };
        let sddl = build_user_pipe_sddl(Some(&user_sid));
        let Ok(stop_event) = (unsafe { CreateEventW(None, true, false, None) }) else {
            note_failure("cannot create stop event");
            return;
        };
        let Ok(pipe_event) = (unsafe { CreateEventW(None, true, false, None) }) else {
            note_failure("cannot create pipe event");
            unsafe {
                let _ = CloseHandle(stop_event);
            }
            return;
        };

        let stop_flag = Arc::clone(&stop);
        let stop_raw = stop_event.0 as usize;
        let stopper = thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(100));
            }
            unsafe {
                let _ = SetEvent(HANDLE(stop_raw as *mut _));
            }
        });

        let mut first_instance = true;
        let mut clients: Vec<thread::JoinHandle<()>> = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            if unsafe { WaitForSingleObject(stop_event, 0) }.0 == WAIT_OBJECT_0.0 {
                break;
            }
            clients.retain(|client| !client.is_finished());
            let pipe = match create_overlapped_pipe(
                AGENT_PIPE_NAME,
                &sddl,
                first_instance,
                16,
                MAX_FRAME_BYTES as u32,
            ) {
                Ok(pipe) => pipe,
                Err(e) => {
                    note_failure(&format!("pipe create failed: {e}"));
                    if unsafe { WaitForSingleObject(stop_event, 250) }.0 == WAIT_OBJECT_0.0 {
                        break;
                    }
                    continue;
                }
            };
            first_instance = false;
            if connect_overlapped(pipe, pipe_event, stop_event) {
                // BUG-018: one thread per client so a trickling/slow
                // client cannot wedge the whole agent pipe. The thread
                // owns and closes its pipe handle (RAII-ish by hand).
                let client_status = Arc::clone(&status);
                let pipe_raw = pipe.0 as usize;
                let stop_raw = stop_event.0 as usize;
                clients.push(thread::spawn(move || {
                    let pipe_h = HANDLE(pipe_raw as *mut std::ffi::c_void);
                    let stop_h = HANDLE(stop_raw as *mut std::ffi::c_void);
                    handle_client(pipe_h, &client_status, stop_h);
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

        stop.store(true, Ordering::Relaxed);
        let _ = stopper.join();
        unsafe {
            let _ = CloseHandle(pipe_event);
            let _ = CloseHandle(stop_event);
        }
    })
}

/// Writes the reply, then waits (bounded by the stream timeout) for the
/// client to read it and hang up. `DisconnectNamedPipe` discards unread
/// pipe data, so disconnecting right after `write_frame` loses the response.
fn finish_client(stream: &mut OverlappedPipeStream, response: &Response) {
    let _ = write_frame(stream, response);
    let mut drain = [0u8; 64];
    while matches!(stream.read(&mut drain), Ok(n) if n > 0) {}
}

fn handle_client(pipe: HANDLE, status: &Arc<Mutex<AgentStatus>>, stop_event: HANDLE) {
    let Ok(mut stream) = OverlappedPipeStream::new(pipe, stop_event, PIPE_IO_TIMEOUT_MS) else {
        return;
    };
    let response = match read_request_frame(&mut stream) {
        Ok(envelope) if envelope.v != PROTOCOL_VERSION => Response::Error {
            code: "BAD_VERSION".into(),
            msg: format!("unsupported protocol version {}", envelope.v),
        },
        Ok(envelope) => match envelope.kind.validate() {
            Err(reason) => Response::Error {
                code: "BAD_REQUEST".into(),
                msg: reason.into(),
            },
            Ok(()) if !is_client_allowed(&envelope.kind) => Response::Error {
                code: "FORBIDDEN_REQUEST".into(),
                msg: "request is not allowed through the user-session agent".into(),
            },
            Ok(()) => {
                let request =
                    enforce_configured_profile(envelope.kind, &configured_profile(status));
                match send_request(request) {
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
    finish_client(&mut stream, &response);
}

fn configured_profile(status: &Arc<Mutex<AgentStatus>>) -> String {
    let state = status
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if state.profile.trim().is_empty() {
        String::from("balanced")
    } else {
        state.profile.clone()
    }
}

fn enforce_configured_profile(request: Request, profile: &str) -> Request {
    match request {
        Request::GameStarted { exe_hint, .. } => Request::GameStarted {
            exe_hint,
            profile: profile.to_owned(),
        },
        other => other,
    }
}

/// Requests the user-session agent may relay to the SYSTEM service. Privileged
/// maintenance and mutation requests stay service-only, and `SessionContext`
/// stays agent-only: a launcher client must never spoof the in-session signals.
fn is_client_allowed(req: &Request) -> bool {
    matches!(
        req,
        Request::GameStarted { .. }
            | Request::Off
            | Request::Status
            | Request::DryRun { .. }
            | Request::GetMetrics
            | Request::ProtectApp { .. }
            | Request::RestoreOffender { .. }
    )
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

#[cfg(test)]
#[path = "agent_pipe_server_tests.rs"]
mod tests;
