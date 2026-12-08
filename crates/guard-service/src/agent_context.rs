//! Identity check and ingest for the user-session agent's pipe connections.
//!
//! A `SessionContext` report may only come from the installed `guard-agent.exe`,
//! and its logon session is taken from the pipe, never from the payload. The
//! service keeps running in session 0, so this is the only way it can learn about
//! the interactive session at all.

use crate::paths::log_msg;
use crate::session_feed::SessionFeed;
use radial_ipc::Response;
use std::path::Path;
use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

pub const AGENT_EXE_NAME: &str = "guard-agent.exe";

/// Returns the agent's logon session id, or an error naming what was wrong.
pub fn verified_agent_session(client_pid: u32) -> Result<u32, String> {
    let name = client_image_name(client_pid)?;
    if !name.eq_ignore_ascii_case(AGENT_EXE_NAME) {
        return Err(format!(
            "SessionContext is only accepted from {AGENT_EXE_NAME}, not {name}"
        ));
    }
    let mut session_id = 0u32;
    let ok = unsafe { ProcessIdToSessionId(client_pid, &mut session_id) };
    ok.map_err(|e| format!("ProcessIdToSessionId failed for client PID {client_pid}: {e}"))?;
    Ok(session_id)
}

/// Records one `SessionContext` report and builds the reply.
///
/// The logon session always comes from the pipe, never from the payload, and a
/// report from any session other than the active console session is rejected
/// without touching the feed. The PIDs are stored as exclusion inputs only.
pub fn ingest_session_context(
    client_pid: u32,
    audio_pids: &[u32],
    foreground_pid: Option<u32>,
    feed: &SessionFeed,
    log_path: &Path,
) -> Response {
    let session = match verified_agent_session(client_pid) {
        Ok(session) => session,
        Err(reason) => {
            return Response::Error {
                code: "UNAUTHORIZED_AGENT".into(),
                msg: reason,
            }
        }
    };
    if session != crate::telemetry::active_console_session() {
        log_msg(
            log_path,
            &format!(
                "Rejected SessionContext from session {session}: not the active console session"
            ),
        );
        return Response::Error {
            code: "SESSION_MISMATCH".into(),
            msg: "session context must come from the active console session".into(),
        };
    }
    feed.record(session, audio_pids, foreground_pid);
    // Diagnostics only: the panel and the calibration harness read this line to
    // confirm what the user session reported.
    log_msg(
        log_path,
        &format!(
            "SESSION CONTEXT: session={session} audio=[{}] foreground={foreground_pid:?}",
            audio_pids
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        ),
    );
    Response::Ack {
        message: "session context recorded".into(),
    }
}

fn client_image_name(pid: u32) -> Result<String, String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| format!("cannot inspect client PID {pid}: {e}"))?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let query = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    query.map_err(|e| format!("QueryFullProcessImageNameW failed: {e}"))?;
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    Ok(path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_agent_name_is_accepted() {
        assert!(AGENT_EXE_NAME.eq_ignore_ascii_case("guard-agent.exe"));
        assert!(AGENT_EXE_NAME.eq_ignore_ascii_case("GUARD-AGENT.EXE"));
        assert!(!AGENT_EXE_NAME.eq_ignore_ascii_case("guard-service.exe"));
        assert!(!AGENT_EXE_NAME.eq_ignore_ascii_case("guard-cli.exe"));
    }

    #[test]
    fn an_unknown_pid_is_rejected() {
        // PID 0 is never openable, so this must fail closed before any session use.
        assert!(verified_agent_session(0).is_err());
    }

    #[test]
    fn an_unverifiable_report_never_reaches_the_feed() {
        let feed = SessionFeed::default();
        let log = std::env::temp_dir().join("radial-guard-agent-context-test.log");
        let response = ingest_session_context(0, &[123], Some(456), &feed, &log);
        assert!(matches!(
            response,
            Response::Error { code, .. } if code == "UNAUTHORIZED_AGENT"
        ));
        assert!(feed.snapshot(Some(2), std::time::Instant::now()).is_none());
    }
}
