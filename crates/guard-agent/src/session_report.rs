//! Reports user-session context to the service while a session is active.
//!
//! `guard-service` runs in session 0, where Core Audio sessions and the
//! foreground window of the interactive user do not exist. This thread runs in
//! the user's session and sends `Request::SessionContext` on change or on a light
//! periodic refresh.
//!
//! The session may be started by the launcher, the CLI, or the agent's own
//! detector, so this thread asks the service for the authoritative state instead
//! of trusting the detector's local flag. The probe is every 2 s while idle and
//! every 1 s while active; no context report is sent outside a session.

use crate::pipe_client;
use radial_ipc::{session_context, Request, Response};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Renewal interval for an unchanged report; the service expires reports at 5 s.
const REFRESH: Duration = Duration::from_secs(3);
const TICK: Duration = Duration::from_secs(1);
const IDLE_TICK: Duration = Duration::from_secs(2);
const IDLE_PROBE: Duration = Duration::from_secs(2);
const ACTIVE_PROBE: Duration = Duration::from_secs(1);

type Context = (Vec<u32>, Option<u32>);

/// True when the report differs from the last one, or the refresh is due.
pub(crate) fn report_due(last: Option<&Context>, current: &Context, since: Duration) -> bool {
    match last {
        Some(previous) => previous != current || since >= REFRESH,
        None => true,
    }
}

/// Reads the session context for one report. `None` when the audio
/// probe itself failed (BUG-027): callers must skip this tick instead
/// of reporting a fabricated "no audio" change to the service.
pub(crate) fn collect() -> Option<Context> {
    let audio = session_context::active_audio_pids()?;
    Some((audio, session_context::foreground_pid()))
}

/// Reads the service's authoritative session state.
fn session_active() -> Option<bool> {
    active_from(pipe_client::send_request(Request::Status))
}

/// Extracts the active flag only from a real status response.
fn active_from(response: Result<Response, String>) -> Option<bool> {
    match response {
        Ok(Response::Status { active, .. }) => Some(active),
        _ => None,
    }
}

pub fn spawn(stop: Arc<AtomicBool>) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut last_sent: Option<Context> = None;
        let mut sent_at = Instant::now();
        let mut active = false;
        let mut next_probe = Instant::now();
        // BUG-027: bound how long a stale "active" belief may persist
        // when the status probe keeps failing (service unreachable).
        let mut probe_clean_since: Option<Instant> = None;
        while !stop.load(Ordering::Relaxed) {
            if Instant::now() >= next_probe {
                if let Some(seen) = session_active() {
                    active = seen;
                    probe_clean_since = None;
                } else {
                    let since = *probe_clean_since.get_or_insert_with(Instant::now);
                    if since.elapsed() > Duration::from_secs(30) {
                        active = false;
                    }
                }
                next_probe = Instant::now() + if active { ACTIVE_PROBE } else { IDLE_PROBE };
            }
            if !active {
                if last_sent.take().is_some() {
                    let _ = pipe_client::send_request(Request::SessionContext {
                        active_audio_pids: Vec::new(),
                        foreground_pid: None,
                    });
                }
                sleep_interruptible(&stop, IDLE_TICK);
                continue;
            }
            // BUG-027: a failed audio probe skips this tick entirely —
            // the service keeps its last fresh report (5 s expiry)
            // rather than receiving a fabricated empty one.
            let Some(current) = collect() else {
                sleep_interruptible(&stop, TICK);
                continue;
            };
            if report_due(last_sent.as_ref(), &current, sent_at.elapsed()) {
                let request = Request::SessionContext {
                    active_audio_pids: current.0.clone(),
                    foreground_pid: current.1,
                };
                if pipe_client::send_request(request).is_ok() {
                    last_sent = Some(current);
                    sent_at = Instant::now();
                }
            }
            sleep_interruptible(&stop, TICK);
        }
    })
}

fn sleep_interruptible(stop: &Arc<AtomicBool>, total: Duration) {
    let step = Duration::from_millis(100);
    let mut slept = Duration::ZERO;
    while slept < total {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        thread::sleep(step);
        slept += step;
    }
}

#[cfg(test)]
#[path = "session_report_tests.rs"]
mod tests;
