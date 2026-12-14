//! ETW per-process network bandwidth + ICMP ping monitor + bufferbloat analyzer.

mod lifecycle;
mod probes;
mod process_probe;
pub(crate) use process_probe::active_console_session;
mod rates;
mod sampler;
mod session;

use lifecycle::TelemetryDemand;
use radial_ipc::ProcessBps;
use session::TelemetrySession;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct TelemetrySnapshot {
    pub per_process_bps: Vec<ProcessBps>,
    pub ping_ms: Option<f64>,
    pub baseline_ping_ms: Option<f64>,
    pub diagnosis: Option<String>,
    pub suggestion: Option<String>,
    /// Adaptive inputs measured only while a session is active.
    pub adaptive: crate::adaptive::signals::SessionSignals,
}

enum TelemetryCommand {
    SetSessionActive(bool),
    MetricsRequested,
    Stop,
}

#[derive(Clone)]
pub struct TelemetryControl {
    sender: Sender<TelemetryCommand>,
    pub snapshot: Arc<Mutex<TelemetrySnapshot>>,
}

impl TelemetryControl {
    pub fn set_session_active(&self, active: bool) {
        let _ = self.sender.send(TelemetryCommand::SetSessionActive(active));
    }

    pub fn request_metrics(&self) {
        let _ = self.sender.send(TelemetryCommand::MetricsRequested);
    }
}

pub struct TelemetryHandle {
    control: TelemetryControl,
    worker: Option<JoinHandle<()>>,
}

impl TelemetryHandle {
    /// Starts an idle lifecycle worker; ETW and ICMP begin only when demanded.
    pub fn start(
        log_path: PathBuf,
        active_game_exe: Arc<Mutex<Option<String>>>,
        internet_target: [u8; 4],
        game_target: Option<[u8; 4]>,
        session_feed: Arc<crate::session_feed::SessionFeed>,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(TelemetrySnapshot::default()));
        let worker_snapshot = Arc::clone(&snapshot);
        let worker = thread::spawn(move || {
            run_lifecycle(
                receiver,
                worker_snapshot,
                log_path,
                active_game_exe,
                internet_target,
                game_target,
                session_feed,
            );
        });
        Self {
            control: TelemetryControl { sender, snapshot },
            worker: Some(worker),
        }
    }

    pub fn control(&self) -> TelemetryControl {
        self.control.clone()
    }

    pub fn stop(mut self) {
        let _ = self.control.sender.send(TelemetryCommand::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn run_lifecycle(
    receiver: Receiver<TelemetryCommand>,
    snapshot: Arc<Mutex<TelemetrySnapshot>>,
    log_path: PathBuf,
    active_game_exe: Arc<Mutex<Option<String>>>,
    internet_target: [u8; 4],
    game_target: Option<[u8; 4]>,
    session_feed: Arc<crate::session_feed::SessionFeed>,
) {
    let epoch = Instant::now();
    let mut demand = TelemetryDemand::default();
    let mut session: Option<TelemetrySession> = None;
    let mut stopping = false;

    while !stopping {
        match receiver.recv_timeout(Duration::from_secs(1)) {
            Ok(TelemetryCommand::SetSessionActive(active)) => demand.set_session_active(active),
            Ok(TelemetryCommand::MetricsRequested) => {
                let now_ms = epoch.elapsed().as_millis().min(u64::MAX as u128) as u64;
                demand.request_metrics(now_ms);
            }
            Ok(TelemetryCommand::Stop) => stopping = true,
            Err(RecvTimeoutError::Disconnected) => stopping = true,
            Err(RecvTimeoutError::Timeout) => {}
        }

        let now_ms = epoch.elapsed().as_millis().min(u64::MAX as u128) as u64;
        if demand.should_run(now_ms) && session.is_none() {
            session = Some(TelemetrySession::start(
                log_path.clone(),
                Arc::clone(&active_game_exe),
                Arc::clone(&snapshot),
                internet_target,
                game_target,
                Arc::clone(&session_feed),
            ));
        } else if !demand.should_run(now_ms) {
            if let Some(active) = session.take() {
                active.stop();
                *snapshot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                    TelemetrySnapshot::default();
            }
        }
    }

    if let Some(active) = session.take() {
        active.stop();
    }
}
