//! Event-driven game detector driven by service ETW events and foreground changes.

mod events;
mod foreground;
mod runner;
mod scoring;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
pub use runner::DetectorTask;

#[derive(Debug, Clone, Default)]
pub struct AgentStatus {
    pub active: bool,
    pub rollback_pending: bool,
    pub game_exe: Option<String>,
    pub profile: String,
    pub last_note: Option<String>,
}

pub fn spawn_detector(
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<AgentStatus>>,
    profile: String,
) -> DetectorTask {
    runner::spawn(stop, status, profile)
}
