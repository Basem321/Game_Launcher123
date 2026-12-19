//! Bounded path/session diagnostics. Process ETW telemetry stays in Guard.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineMode {
    Disabled,
    LiveDirect,
    LiveSocks5,
    Simulation,
    RouteOnly,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineDiagnostics {
    pub mode: Option<EngineMode>,
    pub active: bool,
    pub sessions: u32,
    pub configured_paths: u32,
    pub healthy_paths: u32,
    pub datagrams_in: u64,
    pub datagrams_out: u64,
    pub duplicates_dropped: u64,
    pub authentication_failures: u64,
    pub invalid_packets: u64,
    pub rate_limited: u64,
    pub queue_dropped: u64,
    pub expired_sessions: u64,
    pub socket_errors: u64,
    pub events: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct EventLog {
    entries: VecDeque<String>,
    capacity: usize,
}

impl Default for EventLog {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            capacity: 64,
        }
    }
}

impl EventLog {
    pub fn push(&mut self, message: impl Into<String>) {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(message.into());
    }

    pub fn entries(&self) -> impl Iterator<Item = &String> {
        self.entries.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::EventLog;

    #[test]
    fn event_log_is_bounded() {
        let mut log = EventLog::default();
        for index in 0..100 {
            log.push(format!("event-{index}"));
        }
        assert_eq!(log.entries().count(), 64);
        assert_eq!(log.entries().next().map(String::as_str), Some("event-36"));
    }
}
