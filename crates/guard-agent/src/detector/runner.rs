use super::events;
use super::foreground;
use super::scoring::{best_candidate, foreground_state, update_processes, ProcessInfo};
use super::AgentStatus;
use crate::library::{profile_delays, KnownGames};
use crate::pipe_client::send_request;
use crate::scorer::{DebounceAction, GameDebounce};
use radial_ipc::{GuardEventEnvelope, Request, Response};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MIN_EVALUATION_INTERVAL: Duration = Duration::from_millis(500);
const ACTIVATE_BACKOFF_MIN_SECS: u64 = 8;
const ACTIVATE_BACKOFF_MAX_SECS: u64 = 300;

#[derive(Debug, Default)]
pub(super) struct ActivateBackoff {
    pub(super) next_retry_at: Option<Instant>,
    delay_secs: u64,
}

impl ActivateBackoff {
    pub(super) fn is_cooling_down(&self, now: Instant) -> bool {
        self.next_retry_at.is_some_and(|until| now < until)
    }

    pub(super) fn record_failure(&mut self, now: Instant) {
        let secs = if self.delay_secs == 0 {
            ACTIVATE_BACKOFF_MIN_SECS
        } else {
            self.delay_secs
                .saturating_mul(2)
                .min(ACTIVATE_BACKOFF_MAX_SECS)
        };
        self.delay_secs = secs;
        self.next_retry_at = Some(now + Duration::from_secs(secs));
    }

    pub(super) fn reset(&mut self) {
        self.next_retry_at = None;
        self.delay_secs = 0;
    }
}

pub(super) enum DetectorSignal {
    Process(GuardEventEnvelope),
    ForegroundChanged,
    /// BUG-024: (re)subscription established â€” drop stale process state
    /// accumulated across disconnect/disable gaps.
    ResetProcesses,
    Stop,
}

pub struct DetectorTask {
    handle: JoinHandle<()>,
    sender: Sender<DetectorSignal>,
}

impl DetectorTask {
    pub fn stop(self) {
        let _ = self.sender.send(DetectorSignal::Stop);
        let _ = self.handle.join();
    }
}

pub(super) fn spawn(
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<AgentStatus>>,
    profile: String,
) -> DetectorTask {
    let (sender, receiver) = mpsc::channel();
    let subscriber = events::spawn_subscriber(Arc::clone(&stop), sender.clone());
    let (foreground_thread, foreground_handle) = foreground::spawn(sender.clone());
    let handle = thread::spawn(move || {
        let _subscriber = subscriber;
        run_loop(
            stop,
            status,
            profile,
            receiver,
            foreground_thread,
            foreground_handle,
        );
    });
    DetectorTask { handle, sender }
}

fn run_loop(
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<AgentStatus>>,
    profile: String,
    receiver: Receiver<DetectorSignal>,
    foreground_thread: u32,
    foreground_handle: JoinHandle<()>,
) {
    let mut processes = HashMap::<u32, ProcessInfo>::new();
    let (detect_delay, restore_delay) = profile_delays(&profile);
    let mut debounce = GameDebounce::with_delays(detect_delay, restore_delay);
    let mut last_evaluation = None;
    let mut evaluation_pending = false;
    let mut activate_backoff = ActivateBackoff::default();
    // BUG-023: bounded retry for a failed Deactivate (Guard must not
    // stay active after the game exits because one Off call failed).
    let mut deactivate_backoff = ActivateBackoff::default();
    while !stop.load(Ordering::Relaxed) {
        let coalesce_deadline = evaluation_pending
            .then(|| last_evaluation.map(|last| last + MIN_EVALUATION_INTERVAL))
            .flatten();
        let retry_deadline = deactivate_backoff.next_retry_at;
        let deadline = [debounce.next_deadline(), coalesce_deadline, retry_deadline]
            .into_iter()
            .flatten()
            .min();
        let message = match deadline {
            Some(deadline) => {
                receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            }
            None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let now = Instant::now();
        match message {
            Ok(DetectorSignal::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(DetectorSignal::Process(envelope)) if envelope.v == radial_ipc::PROTOCOL_VERSION => {
                apply_action(
                    debounce.advance(now),
                    &mut debounce,
                    &status,
                    &profile,
                    &mut activate_backoff,
                    &mut deactivate_backoff,
                    now,
                );
                update_processes(&mut processes, &envelope.event);
                evaluation_pending = true;
            }
            Ok(DetectorSignal::ResetProcesses) => {
                processes.clear();
                evaluation_pending = true;
            }
            Ok(DetectorSignal::ForegroundChanged) => {
                apply_action(
                    debounce.advance(now),
                    &mut debounce,
                    &status,
                    &profile,
                    &mut activate_backoff,
                    &mut deactivate_backoff,
                    now,
                );
                evaluation_pending = true;
            }
            Ok(DetectorSignal::Process(_)) => {}
            Err(RecvTimeoutError::Timeout) => {
                apply_action(
                    debounce.advance(now),
                    &mut debounce,
                    &status,
                    &profile,
                    &mut activate_backoff,
                    &mut deactivate_backoff,
                    now,
                );
                // BUG-023: retry a previously failed Deactivate once due.
                if !deactivate_backoff.is_cooling_down(now)
                    && deactivate_backoff.next_retry_at.is_some()
                {
                    super::runner_actions::retry_deactivate(&status, &mut deactivate_backoff, now);
                }
            }
        }
        if evaluation_pending && evaluation_due(now, last_evaluation) {
            let known = KnownGames::load_default();
            let candidate = best_candidate(&processes, &known, foreground_state());
            if candidate.is_none() {
                activate_backoff.reset();
            }
            debounce.observe(candidate, now);
            apply_action(
                debounce.advance(now),
                &mut debounce,
                &status,
                &profile,
                &mut activate_backoff,
                &mut deactivate_backoff,
                now,
            );
            last_evaluation = Some(now);
            evaluation_pending = false;
        }
    }
    foreground::stop(foreground_thread, foreground_handle);
}

fn evaluation_due(now: Instant, last_evaluation: Option<Instant>) -> bool {
    last_evaluation.is_none_or(|last| now.duration_since(last) >= MIN_EVALUATION_INTERVAL)
}

fn apply_action(
    action: DebounceAction,
    debounce: &mut GameDebounce,
    status: &Arc<Mutex<AgentStatus>>,
    profile: &str,
    backoff: &mut ActivateBackoff,
    deactivate_backoff: &mut ActivateBackoff,
    now: Instant,
) {
    match action {
        DebounceAction::None => {}
        DebounceAction::Activate { exe, .. } => {
            if backoff.is_cooling_down(now) {
                debounce.force_reset();
                return;
            }
            match send_request(Request::GameStarted {
                exe_hint: exe.clone(),
                profile: profile.to_owned(),
            }) {
                Ok(Response::Ack { message }) => {
                    backoff.reset();
                    // A fresh activation supersedes any pending retry-Off.
                    deactivate_backoff.reset();
                    let mut state = status
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    state.active = true;
                    state.game_exe = Some(exe);
                    state.profile = profile.to_owned();
                    state.last_note = Some(message);
                    drop(state);
                    super::runner_actions::refresh_service_state(status);
                }
                Ok(Response::Error { msg, .. }) | Err(msg) => {
                    backoff.record_failure(now);
                    status
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .last_note = Some(format!("Activate failed: {msg}"));
                    debounce.force_reset();
                    super::runner_actions::refresh_service_state(status);
                }
                _ => {}
            }
        }
        DebounceAction::Deactivate { .. } => {
            backoff.reset();
            super::runner_actions::retry_deactivate(status, deactivate_backoff, now);
        }
    }
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod coalescing_tests;
