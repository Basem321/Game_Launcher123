//! Loopback-only direct UDP relay with isolated per-client upstream sockets.

use super::lifecycle::WorkerHandle;
use super::worker;
use crate::config::{validate_relay_endpoints, ResourceLimits};
use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RelaySessionStats {
    pub active_sessions: usize,
    pub datagrams_in: u64,
    pub datagrams_out: u64,
    pub invalid_packets: u64,
    pub rate_limited: u64,
    pub queue_dropped: u64,
    pub expired_sessions: u64,
    pub socket_errors: u64,
    pub queued_datagrams: usize,
    pub queued_bytes: usize,
}

pub struct LocalUdpRelay {
    local_addr: SocketAddr,
    stats: Arc<Mutex<RelaySessionStats>>,
    worker: WorkerHandle,
}

impl LocalUdpRelay {
    pub fn start_direct(
        bind: SocketAddr,
        destination: SocketAddr,
        limits: ResourceLimits,
    ) -> Result<Self> {
        limits.validate()?;
        validate_relay_endpoints(bind, destination)?;
        let listener = UdpSocket::bind(bind)
            .map_err(|error| EngineError::io("bind local UDP relay", &error))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| EngineError::io("configure local UDP relay", &error))?;
        let local_addr = listener
            .local_addr()
            .map_err(|error| EngineError::io("read local relay address", &error))?;
        let stats = Arc::new(Mutex::new(RelaySessionStats::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stats = Arc::clone(&stats);
        let worker_stop = Arc::clone(&stop);
        let join = thread::spawn(move || {
            worker::run_direct(listener, destination, limits, worker_stop, worker_stats)
        });
        Ok(Self {
            local_addr,
            stats,
            worker: WorkerHandle::new(stop, join),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn stats(&self) -> RelaySessionStats {
        self.stats
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn stop(&mut self) -> Result<()> {
        self.worker.stop()?;
        let mut stats = self
            .stats
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        stats.active_sessions = 0;
        stats.queued_datagrams = 0;
        stats.queued_bytes = 0;
        Ok(())
    }
}
