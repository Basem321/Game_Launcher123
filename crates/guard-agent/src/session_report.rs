//! Reports user-session context to the service while a session is active.
//!
//! `guard-service` runs in session 0, where Core Audio sessions and the
//! foreground window of the interactive user do not exist. This thread runs in
//! the user's session and sends `Request::SessionContext` on change or on a light
//! periodic refresh. Outside an active session it sends nothing at all (a single
//! empty reset on the transition), so there is no idle background traffic.

use crate::detector::AgentStatus;
use crate::pipe_client;
use radial_ipc::{session_context, Request};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Renewal interval for an unchanged report; the service expires reports at 5 s.
const REFRESH: Duration = Duration::from_secs(3);
const TICK: Duration = Duration::from_secs(1);
const IDLE_TICK: Duration = Duration::from_secs(2);

type Context = (Vec<u32>, Option<u32>);

/// True when the report differs from the last one, or the refresh is due.
pub(crate) fn report_due(last: Option<&Context>, current: &Context, since: Duration) -> bool {
    match last {
        Some(previous) => previous != current || since >= REFRESH,
        None => true,
    }
}

/// Reads the session context for one report.
pub(crate) fn collect() -> Context {
    (
        session_context::active_audio_pids(),
        session_context::foreground_pid(),
    )
}

pub fn spawn(stop: Arc<AtomicBool>, status: Arc<Mutex<AgentStatus>>) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut last_sent: Option<Context> = None;
        let mut sent_at = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            let active = status.lock().map(|state| state.active).unwrap_or(false);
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
            let current = collect();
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
