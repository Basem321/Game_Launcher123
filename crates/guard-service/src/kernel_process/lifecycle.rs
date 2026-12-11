use super::session::KernelProcessSession;
use crate::event_hub::EventHub;
use crate::paths::log_msg;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const DISCONNECT_STOP_GRACE_MS: u64 = 5_000;
const ETW_RETRY_MIN_SECS: u64 = 2;
const ETW_RETRY_MAX_SECS: u64 = 30;

/// Pure fake-clock state machine gating `RadialGuardKernelProcess` ETW.
#[derive(Debug, Default)]
pub(crate) struct KernelProcessDemand {
    subscribers: usize,
    guard_enabled: bool,
    stop_deadline_ms: Option<u64>,
}

impl KernelProcessDemand {
    pub(crate) fn set_subscribers(&mut self, count: usize, now_ms: u64) {
        let was_active = self.is_active();
        self.subscribers = count;
        self.update_deadline(was_active, now_ms);
    }

    pub(crate) fn set_guard_enabled(&mut self, enabled: bool, now_ms: u64) {
        let was_active = self.is_active();
        self.guard_enabled = enabled;
        self.update_deadline(was_active, now_ms);
    }

    fn is_active(&self) -> bool {
        self.subscribers > 0 && self.guard_enabled
    }

    fn update_deadline(&mut self, was_active: bool, now_ms: u64) {
        if self.is_active() {
            self.stop_deadline_ms = None;
        } else if was_active {
            self.stop_deadline_ms = Some(now_ms.saturating_add(DISCONNECT_STOP_GRACE_MS));
        }
    }

    pub(crate) fn should_run(&self, now_ms: u64) -> bool {
        self.is_active() || self.stop_deadline_ms.is_some_and(|until| now_ms < until)
    }
}

enum ControlMsg {
    SetSubscribers(usize),
    SetGuardEnabled(bool),
    Shutdown,
}

#[derive(Clone)]
pub(crate) struct KernelProcessControl {
    tx: Sender<ControlMsg>,
}

impl KernelProcessControl {
    pub(crate) fn set_subscribers(&self, count: usize) {
        let _ = self.tx.send(ControlMsg::SetSubscribers(count));
    }

    pub(crate) fn set_guard_enabled(&self, enabled: bool) {
        let _ = self.tx.send(ControlMsg::SetGuardEnabled(enabled));
    }
}

pub(crate) struct KernelProcessHandle {
    control: KernelProcessControl,
    join: Option<JoinHandle<()>>,
}

impl KernelProcessHandle {
    pub(crate) fn start(
        log_path: PathBuf,
        events: EventHub,
        etw_error: Arc<Mutex<Option<String>>>,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let control = KernelProcessControl { tx };
        let join = thread::spawn(move || run_worker(rx, log_path, events, etw_error));
        Self {
            control,
            join: Some(join),
        }
    }

    pub(crate) fn control(&self) -> KernelProcessControl {
        self.control.clone()
    }

    pub(crate) fn stop(mut self) {
        let _ = self.control.tx.send(ControlMsg::Shutdown);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn next_etw_retry_secs(current_secs: u64) -> u64 {
    current_secs
        .saturating_mul(2)
        .clamp(ETW_RETRY_MIN_SECS, ETW_RETRY_MAX_SECS)
}

fn run_worker(
    rx: Receiver<ControlMsg>,
    log_path: PathBuf,
    events: EventHub,
    etw_error: Arc<Mutex<Option<String>>>,
) {
    let origin = Instant::now();
    let mut demand = KernelProcessDemand::default();
    let mut active_session: Option<KernelProcessSession> = None;
    let mut next_retry_at: Option<Instant> = None;
    let mut retry_secs = ETW_RETRY_MIN_SECS;

    loop {
        let timeout = if active_session.is_some() && !demand.is_active() {
            Duration::from_millis(500)
        } else if let Some(deadline) = next_retry_at {
            deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(60))
        } else {
            Duration::from_secs(60)
        };
        match rx.recv_timeout(timeout) {
            Ok(ControlMsg::SetSubscribers(count)) => {
                demand.set_subscribers(count, origin.elapsed().as_millis() as u64);
            }
            Ok(ControlMsg::SetGuardEnabled(enabled)) => {
                demand.set_guard_enabled(enabled, origin.elapsed().as_millis() as u64);
            }
            Ok(ControlMsg::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }

        let now_ms = origin.elapsed().as_millis() as u64;
        if demand.should_run(now_ms) {
            if active_session.is_none()
                && next_retry_at.is_none_or(|deadline| Instant::now() >= deadline)
            {
                match KernelProcessSession::start(log_path.clone(), events.clone()) {
                    Ok(session) => {
                        active_session = Some(session);
                        next_retry_at = None;
                        retry_secs = ETW_RETRY_MIN_SECS;
                        *etw_error
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                    }
                    Err(err) => {
                        *etw_error
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(err);
                        next_retry_at = Some(Instant::now() + Duration::from_secs(retry_secs));
                        retry_secs = next_etw_retry_secs(retry_secs);
                    }
                }
            }
        } else {
            next_retry_at = None;
            retry_secs = ETW_RETRY_MIN_SECS;
            *etw_error
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
            if let Some(session) = active_session.take() {
                session.stop();
                log_msg(
                    &log_path,
                    "Kernel-process ETW session stopped (idle/disabled)",
                );
            }
        }
    }

    if let Some(session) = active_session.take() {
        session.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_idle_does_not_start_kernel_process_etw() {
        let demand = KernelProcessDemand::default();
        assert!(!demand.should_run(0));
        assert!(!demand.should_run(10_000));
    }

    #[test]
    fn etw_retry_backoff_doubles_and_caps_at_thirty_seconds() {
        assert_eq!(next_etw_retry_secs(2), 4);
        assert_eq!(next_etw_retry_secs(4), 8);
        assert_eq!(next_etw_retry_secs(16), 30);
        assert_eq!(next_etw_retry_secs(30), 30);
    }

    #[test]
    fn subscriber_alone_with_guard_disabled_stays_off() {
        let mut demand = KernelProcessDemand::default();
        demand.set_subscribers(1, 100);
        assert!(!demand.should_run(100));
    }

    #[test]
    fn enable_and_subscribe_starts_and_disconnect_stops_within_5s() {
        let mut demand = KernelProcessDemand::default();
        demand.set_subscribers(1, 1_000);
        assert!(!demand.should_run(1_000));

        demand.set_guard_enabled(true, 1_500);
        assert!(demand.should_run(1_500));

        demand.set_subscribers(0, 2_000);
        assert!(demand.should_run(2_000));
        assert!(demand.should_run(6_999));
        assert!(!demand.should_run(7_000));
    }

    #[test]
    fn guard_disable_stops_within_5s_and_reconnect_before_deadline_keeps_running() {
        let mut demand = KernelProcessDemand::default();
        demand.set_subscribers(1, 0);
        demand.set_guard_enabled(true, 0);
        assert!(demand.should_run(100));

        demand.set_guard_enabled(false, 1_000);
        assert!(demand.should_run(5_999));
        assert!(!demand.should_run(6_000));

        // Re-enable before deadline cancels stop
        demand.set_guard_enabled(true, 4_000);
        assert!(demand.should_run(10_000));
    }
}
