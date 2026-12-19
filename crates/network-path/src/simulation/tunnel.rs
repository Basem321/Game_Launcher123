//! Deterministic loopback multipath tunnel simulator (no OS networking).

mod events;
mod sim_config;

pub use events::{SendReport, SimEvent, SimStats};
pub use sim_config::SimConfig;

use super::client::{ClientStats, SimClient};
use super::link::{DeterministicNetwork, SimDatagram, SimDirection};
use super::peer::{PeerStats, SimPeer};
use crate::error::{EngineError, Result};
use crate::multipath::RelayPath;
use crate::protocol::{random_session_id, Destination, Keyring};

pub struct SimulatedTunnel {
    config: SimConfig,
    session_id: u64,
    destination: Destination,
    pub(super) network: DeterministicNetwork,
    pub(super) client: SimClient,
    pub(super) peer: SimPeer,
}

impl SimulatedTunnel {
    pub fn new(config: SimConfig) -> Result<Self> {
        config.validate()?;
        let session_id = match config.session_id {
            Some(id) => id,
            None => random_session_id()?,
        };
        let network = DeterministicNetwork::new(config.seed, &config.links)?;
        let client = SimClient::new(
            session_id,
            Keyring::new(config.client_to_peer_key),
            Keyring::new(config.peer_to_client_key),
            config.paths.clone(),
            config.policy,
            config.duplication_cap,
            &config.limits,
        )?;
        let peer = SimPeer::new(
            session_id,
            Keyring::new(config.client_to_peer_key),
            Keyring::new(config.peer_to_client_key),
            config.destination,
            &config.limits,
        );
        Ok(Self {
            destination: Destination::from_socket(config.destination),
            session_id,
            network,
            client,
            peer,
            config,
        })
    }

    pub fn session_id(&self) -> u64 {
        self.session_id
    }

    pub fn destination(&self) -> &Destination {
        &self.destination
    }

    pub fn paths(&self) -> &[RelayPath] {
        self.client.manager.paths()
    }

    pub fn healthy_paths(&self, now_ms: u64) -> usize {
        self.client.manager.healthy_count(now_ms)
    }

    pub fn forwarded(&self) -> &[Vec<u8>] {
        &self.peer.forwarded
    }

    pub fn establish(&mut self, now_ms: u64) -> Result<()> {
        require_clock(now_ms)?;
        let path_id = self
            .config
            .paths
            .first()
            .map(|path| path.path_id)
            .ok_or_else(|| EngineError::new("UnknownPath", "no configured path"))?;
        let max_payload = self.config.limits.max_payload;
        self.client.establish(
            path_id,
            self.destination.clone(),
            now_ms,
            &mut self.network,
            max_payload,
        )
    }

    pub fn send_data(&mut self, payload: &[u8], now_ms: u64) -> Result<SendReport> {
        require_clock(now_ms)?;
        let max_payload = self.config.limits.max_payload;
        self.client
            .send_data(payload, now_ms, &mut self.network, max_payload)
    }

    pub fn send_probe(&mut self, path_id: u16, now_ms: u64) -> Result<Option<u64>> {
        require_clock(now_ms)?;
        let max_payload = self.config.limits.max_payload;
        self.client
            .send_probe(path_id, now_ms, &mut self.network, max_payload)
    }

    pub fn pump(&mut self, now_ms: u64) -> Result<Vec<SimEvent>> {
        let limits = self.config.limits.clone();
        let mut events = self.client.expire_probes(now_ms, &limits);
        for _ in 0..64 {
            let mut progressed = false;
            let uplink = self.network.drain_ready(SimDirection::Uplink, now_ms);
            for delivery in uplink {
                progressed = true;
                if let Some(event) =
                    self.peer
                        .handle_uplink(delivery, now_ms, &mut self.network, limits.max_payload)
                {
                    events.push(event);
                }
            }
            let downlink = self.network.drain_ready(SimDirection::Downlink, now_ms);
            for delivery in downlink {
                progressed = true;
                if let Some(event) =
                    self.client
                        .handle_downlink(delivery, now_ms, limits.max_payload, &limits)
                {
                    events.push(event);
                }
            }
            if !progressed {
                break;
            }
        }
        Ok(events)
    }

    pub fn rotate_keys(
        &mut self,
        client_to_peer: [u8; 32],
        peer_to_client: [u8; 32],
    ) -> Result<()> {
        if self.client.closed {
            return Err(EngineError::new("SessionClosed", "session is closed"));
        }
        if !self.client.established {
            return Err(EngineError::new(
                "SessionNotEstablished",
                "session must be established before rotating keys",
            ));
        }
        self.client.rotate_keys(client_to_peer, peer_to_client);
        self.peer.rotate_rx(client_to_peer);
        self.peer.rotate_tx(peer_to_client);
        Ok(())
    }

    pub fn teardown(&mut self, now_ms: u64) -> Result<()> {
        require_clock(now_ms)?;
        let max_payload = self.config.limits.max_payload;
        self.client.teardown(now_ms, &mut self.network, max_payload)
    }

    pub fn expire(&mut self, now_ms: u64) -> Option<SimEvent> {
        if self
            .peer
            .expire(now_ms, self.config.limits.session_idle_seconds)
        {
            Some(SimEvent::Expired {
                session_id: self.session_id,
            })
        } else {
            None
        }
    }

    /// Inject a raw datagram for malformed/tamper tests; never exposed to UI.
    pub fn inject_raw(
        &mut self,
        direction: SimDirection,
        path_id: u16,
        bytes: Vec<u8>,
        deliver_ms: u64,
    ) -> Result<()> {
        self.network.inject(
            direction,
            SimDatagram {
                path_id,
                payload: bytes,
                deliver_ms,
            },
        )
    }

    pub fn stats(&self) -> SimStats {
        let network = self.network.stats().clone();
        let client: &ClientStats = &self.client.stats;
        let peer: &PeerStats = &self.peer.stats;
        SimStats {
            network,
            setup_requests: client.setup_sent,
            setup_accepted: peer.setup_accepted,
            established: self.client.established,
            closed: self.client.closed,
            data_messages_sent: client.data_sent,
            copies_scheduled: client.copies_scheduled,
            datagrams_forwarded: peer.forwarded,
            duplicates_dropped: peer.duplicates_dropped,
            probes_sent: client.probes_sent,
            probes_answered: peer.probes_answered,
            probes_completed: client.probes_completed,
            probes_failed: client.probes_failed,
            probes_rate_limited: client.probes_rate_limited,
            duplicate_responses: client.duplicate_responses,
            auth_failures: client.auth_failures + peer.auth_failures,
            invalid_packets: client.invalid_packets + peer.invalid_packets,
            teardowns: peer.teardowns,
            expired_sessions: peer.expired,
        }
    }
}

fn require_clock(now_ms: u64) -> Result<()> {
    if now_ms == 0 {
        return Err(EngineError::invalid("simulated clock must be nonzero"));
    }
    Ok(())
}
