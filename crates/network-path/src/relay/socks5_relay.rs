//! Loopback relay that forwards explicit client datagrams through one
//! isolated SOCKS5 UDP ASSOCIATE session per local client.

mod engine;

use super::lifecycle::WorkerHandle;
use super::local_relay::RelaySessionStats;
use crate::config::{validate_relay_endpoints, ResourceLimits};
use crate::error::{EngineError, Result};
use engine::run_socks;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;

pub struct Socks5UdpRelay {
    local_addr: SocketAddr,
    stats: Arc<Mutex<RelaySessionStats>>,
    worker: WorkerHandle,
}

impl Socks5UdpRelay {
    pub fn start(
        bind: SocketAddr,
        proxy: SocketAddr,
        destination: SocketAddr,
        auth: Option<(String, String)>,
        limits: ResourceLimits,
    ) -> Result<Self> {
        limits.validate()?;
        validate_relay_endpoints(bind, destination)?;
        if proxy.port() == 0 || proxy.ip().is_unspecified() || proxy.ip().is_multicast() {
            return Err(EngineError::invalid(
                "SOCKS5 proxy must be a specified unicast endpoint with a nonzero port",
            ));
        }
        let listener = UdpSocket::bind(bind)
            .map_err(|error| EngineError::io("bind SOCKS5 local relay", &error))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| EngineError::io("configure SOCKS5 local relay", &error))?;
        let local_addr = listener
            .local_addr()
            .map_err(|error| EngineError::io("read SOCKS5 relay address", &error))?;
        let stats = Arc::new(Mutex::new(RelaySessionStats::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stats = Arc::clone(&stats);
        let worker_stop = Arc::clone(&stop);
        let join = thread::spawn(move || {
            run_socks(
                listener,
                proxy,
                destination,
                auth,
                limits,
                worker_stop,
                worker_stats,
            )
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
