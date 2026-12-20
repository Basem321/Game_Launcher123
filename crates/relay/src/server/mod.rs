//! Authenticated UDP relay server: handshake admission, session table,
//! replay/rate bounds, destination filtering, and bounded upstream pumping.

mod packets;
mod state;
mod upstream;

use crate::config::RelayConfig;
use crate::policy::DestinationPolicy;
use radial_network_path::protocol::Destination;
use radial_network_path::remote::ServerIdentity;
use serde::Serialize;
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use state::Engine;

#[derive(Debug, Clone, Default, Serialize)]
pub struct RelayStats {
    pub active_sessions: usize,
    pub accepted_handshakes: u64,
    pub rejected_handshakes: u64,
    pub unauthorized_handshakes: u64,
    pub handshake_replays: u64,
    pub authenticated_packets: u64,
    pub invalid_packets: u64,
    pub authentication_failures: u64,
    pub replay_dropped: u64,
    pub rate_limited: u64,
    pub probes: u64,
    pub setups: u64,
    pub blocked_destinations: u64,
    pub data_forwarded: u64,
    pub data_returned: u64,
    pub no_destination_dropped: u64,
    pub oversized_dropped: u64,
    pub expired_sessions: u64,
    pub socket_errors: u64,
}

pub(crate) struct Outbound {
    pub addr: SocketAddr,
    pub bytes: Vec<u8>,
}

pub struct RelayServer {
    pub(crate) config: RelayConfig,
    pub(crate) current: ServerIdentity,
    pub(crate) previous: Option<ServerIdentity>,
    pub(crate) clients: HashMap<[u8; 32], String>,
    pub(crate) policy: DestinationPolicy,
}

impl RelayServer {
    pub fn new(
        config: RelayConfig,
        current: ServerIdentity,
        previous: Option<ServerIdentity>,
        clients: HashMap<[u8; 32], String>,
    ) -> Result<Self, String> {
        config.validate()?;
        if previous
            .as_ref()
            .is_some_and(|prev| prev.public_key() == current.public_key())
        {
            return Err("previous and current relay keys are identical".into());
        }
        let policy = DestinationPolicy::from_config(&config)?;
        Ok(Self {
            config,
            current,
            previous,
            clients,
            policy,
        })
    }

    pub fn from_dir(dir: &std::path::Path) -> Result<Self, String> {
        let config = crate::files::read_config(dir)?;
        let (current, previous) = crate::files::read_server_keys(dir)?;
        let clients = crate::files::read_clients(dir)?.lookup_map()?;
        Self::new(config, current, previous, clients)
    }

    pub fn public_key(&self) -> [u8; 32] {
        self.current.public_key()
    }

    pub fn config(&self) -> &RelayConfig {
        &self.config
    }

    pub fn client_count(&self) -> usize {
        self.clients.len()
    }

    /// Binds a socket for tests or service adapters. The server normally
    /// binds its configured listen address.
    pub fn bind_std(&self, bind_override: Option<SocketAddr>) -> Result<UdpSocket, String> {
        let addr = bind_override.unwrap_or(self.config.listen_addr()?);
        if addr.port() == 0 && bind_override.is_none() {
            return Err("listen port cannot be zero".into());
        }
        let socket =
            UdpSocket::bind(addr).map_err(|error| format!("bind relay socket failed: {error}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|error| format!("configure relay socket failed: {error}"))?;
        Ok(socket)
    }

    pub fn spawn(self, socket: UdpSocket) -> RunningRelay {
        let local_addr = socket
            .local_addr()
            .expect("bound relay socket has local address");
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(Mutex::new(RelayStats::default()));
        let worker_stop = Arc::clone(&stop);
        let worker_stats = Arc::clone(&stats);
        let join = thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(_) => return,
            };
            runtime.block_on(async move {
                let listener = match tokio::net::UdpSocket::from_std(socket) {
                    Ok(listener) => listener,
                    Err(_) => return,
                };
                run_loop(listener, self, worker_stop, worker_stats).await;
            });
        });
        RunningRelay {
            local_addr,
            stop,
            stats,
            join: Some(join),
        }
    }

    pub fn run_forever(self) -> Result<(), String> {
        let socket = self.bind_std(None)?;
        let local_addr = socket.local_addr().map_err(|error| error.to_string())?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| format!("relay runtime failed: {error}"))?;
        runtime.block_on(async move {
            let listener = tokio::net::UdpSocket::from_std(socket)
                .map_err(|error| format!("relay socket failed: {error}"))?;
            let stop = Arc::new(AtomicBool::new(false));
            let stats = Arc::new(Mutex::new(RelayStats::default()));
            println!("radial-relay listening on {local_addr}");
            tokio::select! {
                _ = run_loop(listener, self, stop, stats) => {}
                result = tokio::signal::ctrl_c() => {
                    if result.is_err() {
                        return Err("could not listen for shutdown signal".into());
                    }
                }
            }
            Ok(())
        })
    }
}

pub struct RunningRelay {
    local_addr: SocketAddr,
    stop: Arc<AtomicBool>,
    stats: Arc<Mutex<RelayStats>>,
    join: Option<thread::JoinHandle<()>>,
}

impl RunningRelay {
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn stats(&self) -> RelayStats {
        self.stats
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn stop(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Release);
        if let Some(join) = self.join.take() {
            join.join()
                .map_err(|_| "relay worker panicked".to_owned())?;
        }
        Ok(())
    }
}

impl Drop for RunningRelay {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

async fn run_loop(
    listener: tokio::net::UdpSocket,
    server: RelayServer,
    stop: Arc<AtomicBool>,
    shared_stats: Arc<Mutex<RelayStats>>,
) {
    let mut engine = Engine::new(server, Instant::now());
    let mut buffer = vec![0u8; 4096];
    let mut ticker = tokio::time::interval(Duration::from_millis(2));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }
        tokio::select! {
            received = listener.recv_from(&mut buffer) => {
                if let Ok((length, source)) = received {
                    let packet = buffer[..length].to_vec();
                    if let Some(outbound) = engine.handle_datagram(source, &packet) {
                        let _ = listener.send_to(&outbound.bytes, outbound.addr).await;
                    }
                    let outbound = engine.pump_upstream();
                    for item in outbound {
                        let _ = listener.send_to(&item.bytes, item.addr).await;
                    }
                    engine.publish(&shared_stats);
                }
            }
            _ = ticker.tick() => {
                let now = Instant::now();
                engine.maintenance(now);
                let outbound = engine.pump_upstream();
                for item in outbound {
                    let _ = listener.send_to(&item.bytes, item.addr).await;
                }
                engine.publish(&shared_stats);
            }
        }
    }
    engine.shutdown();
    engine.publish(&shared_stats);
}

/// Fixed destination helper used by documentation and tests without exposing
/// policy internals.
pub fn destination_ip(destination: &Destination) -> Option<SocketAddr> {
    destination.socket_addr()
}

#[cfg(test)]
mod tests;
