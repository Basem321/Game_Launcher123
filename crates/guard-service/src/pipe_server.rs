//! Named Pipe server with SDDL SID DACL, overlapped stop wakeup, and client path validation.

use crate::engine::{status_response_from_disk, GuardEngine};
use crate::paths::log_msg;
use radial_ipc::pipe_server::{
    build_user_pipe_sddl, run_overlapped_accept_loop, OverlappedPipeStream,
};
use radial_ipc::{
    read_request_frame, write_frame, Request, Response, MAX_FRAME_BYTES, PIPE_NAME,
    PROTOCOL_VERSION,
};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Pipes::GetNamedPipeClientProcessId;
use windows::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

const PIPE_IO_TIMEOUT_MS: u32 = 10_000;
const PIPE_MAX_INSTANCES: u32 = 16;

/// Runs the blocking Named Pipe accept loop until `stop_event` is signaled.
pub fn run_pipe_loop(
    engine: Arc<Mutex<GuardEngine>>,
    stop_event: HANDLE,
    off_signal: Arc<AtomicBool>,
    etw_error: Arc<Mutex<Option<String>>>,
    session_feed: Arc<crate::session_feed::SessionFeed>,
) {
    let (sddl, log_path, status) = {
        let guard = engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            build_user_pipe_sddl(guard.cfg.allowed_user_sid.as_deref()),
            guard.paths.log_file.clone(),
            StatusSnapshot {
                paths: guard.paths.clone(),
                warnings: guard.profile_warnings(),
            },
        )
    };

    let err_log = log_path.clone();
    run_overlapped_accept_loop(
        PIPE_NAME,
        &sddl,
        PIPE_MAX_INSTANCES,
        MAX_FRAME_BYTES as u32,
        stop_event,
        move |err| log_msg(&err_log, &format!("{err}; retrying")),
        move |pipe, stop| {
            handle_client(
                pipe,
                &engine,
                stop,
                &off_signal,
                &status,
                &etw_error,
                &session_feed,
            );
        },
    );
}

struct StatusSnapshot {
    paths: crate::paths::GuardPaths,
    warnings: Vec<String>,
}

fn handle_client(
    pipe: HANDLE,
    engine: &Arc<Mutex<GuardEngine>>,
    stop_event: HANDLE,
    off_signal: &AtomicBool,
    status: &StatusSnapshot,
    etw_error: &Arc<Mutex<Option<String>>>,
    session_feed: &Arc<crate::session_feed::SessionFeed>,
) {
    let (install_dir, log_path) = {
        let guard = engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (guard.cfg.install_dir.clone(), guard.paths.log_file.clone())
    };

    let mut client_pid: u32 = 0;
    if unsafe { GetNamedPipeClientProcessId(pipe, &mut client_pid) }.is_err() {
        return;
    }

    let Ok(mut stream) = OverlappedPipeStream::new(pipe, stop_event, PIPE_IO_TIMEOUT_MS) else {
        log_msg(&log_path, "CreateEventW failed for client I/O");
        return;
    };

    if let Err(reason) = crate::client_verify::verify_client_exe(client_pid, &install_dir) {
        log_msg(
            &log_path,
            &format!("Rejected IPC client PID {client_pid}: {reason}"),
        );
        finish_client(
            &mut stream,
            &Response::Error {
                code: "UNAUTHORIZED_CLIENT".into(),
                msg: reason,
            },
        );
        return;
    }

    loop {
        let env = match read_request_frame(&mut stream) {
            Ok(env) => env,
            Err(error) => {
                // BUG-011: an idle-timeout close is quiet — writing a
                // spurious BAD_REQUEST frame to a healthy-but-idle
                // persistent client (and then dropping it) was wrong.
                if error.kind() != std::io::ErrorKind::UnexpectedEof
                    && error.kind() != std::io::ErrorKind::Interrupted
                    && error.kind() != std::io::ErrorKind::TimedOut
                {
                    let _ = write_frame(
                        &mut stream,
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
        } else if matches!(&env.kind, Request::Status) {
            let mut warnings = status.warnings.to_vec();
            if let Some(err) = etw_error
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .as_ref()
            {
                warnings.push(err.clone());
            }
            match engine.try_lock() {
                Ok(mut engine) => {
                    let mut response = engine.handle(Request::Status);
                    if let Response::Status {
                        warnings: response_warnings,
                        ..
                    } = &mut response
                    {
                        response_warnings.extend(warnings);
                    }
                    response
                }
                Err(_) => status_response_from_disk(&status.paths, &warnings),
            }
        } else if matches!(&env.kind, Request::Off) {
            off_signal.store(true, Ordering::Release);
            engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .handle(env.kind)
        } else if let Request::SessionContext {
            active_audio_pids,
            foreground_pid,
        } = &env.kind
        {
            crate::agent_context::ingest_session_context(
                client_pid,
                active_audio_pids,
                *foreground_pid,
                session_feed,
                &log_path,
            )
        } else if request_requires_elevation(&env.kind) {
            match client_is_elevated(client_pid) {
                Ok(true) => engine
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .handle(env.kind),
                Ok(false) => Response::Error {
                    code: "ADMIN_REQUIRED".into(),
                    msg: "RecoverForceClear requires an elevated administrator client".into(),
                },
                Err(reason) => Response::Error {
                    code: "CLIENT_ELEVATION_UNKNOWN".into(),
                    msg: format!("cannot verify client elevation: {reason}"),
                },
            }
        } else {
            engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .handle(env.kind)
        };
        if write_frame(&mut stream, &resp).is_err() {
            break;
        }
    }
}

/// Writes the reply and waits (bounded by the stream timeout) for the client
/// to read it and hang up: `DisconnectNamedPipe` discards unread pipe data.
fn finish_client(stream: &mut OverlappedPipeStream, response: &Response) {
    let _ = write_frame(stream, response);
    let mut drain = [0u8; 64];
    while matches!(stream.read(&mut drain), Ok(n) if n > 0) {}
}

fn request_requires_elevation(request: &radial_ipc::Request) -> bool {
    matches!(request, radial_ipc::Request::RecoverForceClear)
}

fn client_is_elevated(pid: u32) -> Result<bool, String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| format!("OpenProcess({pid}) failed: {e}"))?;
    let mut token = HANDLE::default();
    if let Err(error) = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } {
        unsafe {
            let _ = CloseHandle(process);
        }
        return Err(format!("OpenProcessToken({pid}) failed: {error}"));
    }

    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0u32;
    let result = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    unsafe {
        let _ = CloseHandle(token);
        let _ = CloseHandle(process);
    }
    result.map_err(|e| format!("GetTokenInformation(TokenElevation, {pid}) failed: {e}"))?;
    Ok(elevation.TokenIsElevated != 0)
}

#[cfg(test)]
mod tests {
    use super::request_requires_elevation;
    use radial_ipc::pipe_server::build_user_pipe_sddl;
    use radial_ipc::Request;

    #[test]
    fn user_acl_is_read_write_without_append_or_dac_control() {
        let sddl = build_user_pipe_sddl(Some("S-1-5-21-100"));
        assert!(sddl.contains("(A;;0x00120183;;;S-1-5-21-100)"));
        assert!(!sddl.contains("(A;;GA;;;S-1-5-21-100)"));
        assert!(!sddl.contains("(A;;GRGW;;;S-1-5-21-100)"));
        assert!(build_user_pipe_sddl(None).contains("(A;;GA;;;SY)(A;;GA;;;BA)"));
    }

    #[test]
    fn force_clear_is_the_only_request_that_requires_elevation() {
        assert!(request_requires_elevation(&Request::RecoverForceClear));
        assert!(!request_requires_elevation(&Request::Recover));
        assert!(!request_requires_elevation(&Request::Off));
    }
}
