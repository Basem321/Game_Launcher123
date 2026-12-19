//! Simulator reports, events, and bounded aggregate statistics.

use super::super::link::NetworkStats;
use crate::multipath::PathHealth;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendReport {
    pub sequence: u64,
    pub selected_paths: Vec<u16>,
    pub copies_scheduled: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SimEvent {
    SetupAccepted {
        session_id: u64,
    },
    SessionEstablished {
        session_id: u64,
    },
    Forwarded {
        path_id: u16,
        bytes: usize,
    },
    DuplicateDropped {
        path_id: u16,
        sequence: u64,
    },
    ProbeResult {
        path_id: u16,
        rtt_ms: Option<f64>,
        health: PathHealth,
        samples: u32,
        score_ms: Option<f64>,
    },
    DataReceived {
        path_id: u16,
        bytes: usize,
    },
    Teardown {
        session_id: u64,
    },
    Expired {
        session_id: u64,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimStats {
    pub network: NetworkStats,
    pub setup_requests: u64,
    pub setup_accepted: u64,
    pub established: bool,
    pub closed: bool,
    pub data_messages_sent: u64,
    pub copies_scheduled: u64,
    pub datagrams_forwarded: u64,
    pub duplicates_dropped: u64,
    pub probes_sent: u64,
    pub probes_answered: u64,
    pub probes_completed: u64,
    pub probes_failed: u64,
    pub probes_rate_limited: u64,
    pub duplicate_responses: u64,
    pub auth_failures: u64,
    pub invalid_packets: u64,
    pub teardowns: u64,
    pub expired_sessions: u64,
}
