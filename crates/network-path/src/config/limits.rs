//! Bounded resource limits for the network path engine.

use super::{DEFAULT_PAYLOAD, MAX_DATAGRAM};
use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceLimits {
    pub max_sessions: usize,
    pub max_paths: usize,
    pub max_payload: usize,
    pub max_queue_datagrams: usize,
    pub max_queue_bytes: usize,
    pub dedup_window: usize,
    pub max_fec_group: usize,
    pub probe_interval_ms: u64,
    pub probe_timeout_ms: u64,
    pub max_probe_per_second: u32,
    pub max_retries: u32,
    pub session_idle_seconds: u64,
    pub client_packets_per_second: u32,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_sessions: 64,
            max_paths: 2,
            max_payload: DEFAULT_PAYLOAD,
            max_queue_datagrams: 256,
            max_queue_bytes: 256 * 1024,
            dedup_window: 1024,
            max_fec_group: 0,
            probe_interval_ms: 5000,
            probe_timeout_ms: 800,
            max_probe_per_second: 4,
            max_retries: 1,
            session_idle_seconds: 120,
            client_packets_per_second: 256,
        }
    }
}

impl ResourceLimits {
    pub fn validate(&self) -> Result<()> {
        let valid = (1..=128).contains(&self.max_sessions)
            && (1..=4).contains(&self.max_paths)
            && (64..=MAX_DATAGRAM).contains(&self.max_payload)
            && (1..=1024).contains(&self.max_queue_datagrams)
            && (1024..=1024 * 1024).contains(&self.max_queue_bytes)
            && (64..=4096).contains(&self.dedup_window)
            && self.max_fec_group == 0
            && (1000..=60_000).contains(&self.probe_interval_ms)
            && (50..=5000).contains(&self.probe_timeout_ms)
            && (1..=4).contains(&self.max_probe_per_second)
            && self.max_retries <= 2
            && (5..=3600).contains(&self.session_idle_seconds)
            && (1..=10_000).contains(&self.client_packets_per_second);
        valid.then_some(()).ok_or_else(|| {
            EngineError::invalid("one or more resource limits exceed the documented hard bounds")
        })
    }
}
