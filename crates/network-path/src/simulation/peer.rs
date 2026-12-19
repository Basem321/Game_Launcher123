//! Authenticated loopback peer state: session setup, replay/dedup, probes, teardown.

use super::link::{DeterministicNetwork, SimDatagram, SimDirection};
use super::tunnel::SimEvent;
use crate::config::ResourceLimits;
use crate::error::EngineError;
use crate::multipath::ReplaySessions;
use crate::protocol::{Destination, Direction, Keyring, MessageType, Packet};
use std::net::SocketAddr;
use std::time::Instant;

#[derive(Debug, Clone, Default)]
pub(super) struct PeerStats {
    pub setup_accepted: u64,
    pub forwarded: u64,
    pub duplicates_dropped: u64,
    pub probes_answered: u64,
    pub teardowns: u64,
    pub expired: u64,
    pub auth_failures: u64,
    pub invalid_packets: u64,
}

pub(super) struct SimPeer {
    pub session_id: u64,
    pub rx_keys: Keyring,
    pub tx_keys: Keyring,
    pub replay: ReplaySessions,
    pub expected_destination: SocketAddr,
    pub destination: Option<Destination>,
    pub last_activity_ms: u64,
    pub forwarded: Vec<Vec<u8>>,
    pub stats: PeerStats,
}

impl SimPeer {
    pub fn new(
        session_id: u64,
        rx_keys: Keyring,
        tx_keys: Keyring,
        expected_destination: SocketAddr,
        limits: &ResourceLimits,
    ) -> Self {
        Self {
            session_id,
            rx_keys,
            tx_keys,
            replay: ReplaySessions::new(limits.max_sessions, limits.dedup_window),
            expected_destination,
            destination: None,
            last_activity_ms: 0,
            forwarded: Vec::new(),
            stats: PeerStats::default(),
        }
    }

    pub fn handle_uplink(
        &mut self,
        delivery: SimDatagram,
        now_ms: u64,
        network: &mut DeterministicNetwork,
        max_payload: usize,
    ) -> Option<SimEvent> {
        let mut packet = match Packet::open(
            &delivery.payload,
            &self.rx_keys,
            Direction::ClientToPeer,
            now_ms,
            max_payload,
        ) {
            Ok(packet) => packet,
            Err(error) => {
                self.record_error(&error);
                return None;
            }
        };
        if packet.header.session_id != self.session_id || packet.header.path_id != delivery.path_id
        {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        match packet.header.message_type {
            MessageType::SessionSetup => self.accept_setup(&packet, &delivery, now_ms, network),
            MessageType::Data => self.accept_data(&mut packet, &delivery, now_ms),
            MessageType::Probe => self.answer_probe(&packet, &delivery, now_ms, network),
            MessageType::SessionTeardown => self.accept_teardown(&packet, now_ms),
            MessageType::ProbeResponse | MessageType::Heartbeat | MessageType::PathHealth => {
                self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
                None
            }
        }
    }

    fn accept_setup(
        &mut self,
        packet: &Packet,
        delivery: &SimDatagram,
        now_ms: u64,
        network: &mut DeterministicNetwork,
    ) -> Option<SimEvent> {
        if self.destination.is_some() {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        let (destination, _) = match Destination::decode(&packet.payload) {
            Ok(value) if value.0.socket_addr() == Some(self.expected_destination) => value,
            _ => {
                self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
                return None;
            }
        };
        if !self.replay.create(self.session_id, Instant::now()) {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        if self
            .replay
            .accept(self.session_id, packet.header.sequence, Instant::now())
            .is_none()
        {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        self.destination = Some(destination);
        self.last_activity_ms = now_ms;
        self.stats.setup_accepted = self.stats.setup_accepted.saturating_add(1);
        let ack = Packet::new(
            MessageType::Heartbeat,
            self.session_id,
            packet.header.sequence,
            packet.header.path_id,
            now_ms,
            Vec::new(),
        );
        if let Ok(wire) = ack.seal(&self.tx_keys, Direction::PeerToClient, 128) {
            let _ = network.send(SimDirection::Downlink, delivery.path_id, wire, now_ms);
        }
        Some(SimEvent::SetupAccepted {
            session_id: self.session_id,
        })
    }

    fn accept_data(
        &mut self,
        packet: &mut Packet,
        delivery: &SimDatagram,
        now_ms: u64,
    ) -> Option<SimEvent> {
        if self.destination.is_none() {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        let acceptance =
            self.replay
                .accept(self.session_id, packet.header.sequence, Instant::now())?;
        if !matches!(
            acceptance,
            crate::multipath::Acceptance::First
                | crate::multipath::Acceptance::Newest
                | crate::multipath::Acceptance::OutOfOrder
        ) {
            self.stats.duplicates_dropped = self.stats.duplicates_dropped.saturating_add(1);
            return Some(SimEvent::DuplicateDropped {
                path_id: delivery.path_id,
                sequence: packet.header.sequence,
            });
        }
        self.last_activity_ms = now_ms;
        self.stats.forwarded = self.stats.forwarded.saturating_add(1);
        self.forwarded.push(std::mem::take(&mut packet.payload));
        Some(SimEvent::Forwarded {
            path_id: delivery.path_id,
            bytes: self.forwarded.last().map_or(0, Vec::len),
        })
    }

    fn answer_probe(
        &mut self,
        packet: &Packet,
        delivery: &SimDatagram,
        now_ms: u64,
        network: &mut DeterministicNetwork,
    ) -> Option<SimEvent> {
        if self.destination.is_none() {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        let acceptance =
            self.replay
                .accept(self.session_id, packet.header.sequence, Instant::now())?;
        if !matches!(
            acceptance,
            crate::multipath::Acceptance::First
                | crate::multipath::Acceptance::Newest
                | crate::multipath::Acceptance::OutOfOrder
        ) {
            return None;
        }
        self.last_activity_ms = now_ms;
        self.stats.probes_answered = self.stats.probes_answered.saturating_add(1);
        let response = Packet::new(
            MessageType::ProbeResponse,
            self.session_id,
            packet.header.sequence,
            packet.header.path_id,
            now_ms,
            Vec::new(),
        );
        if let Ok(wire) = response.seal(&self.tx_keys, Direction::PeerToClient, 64) {
            let _ = network.send(SimDirection::Downlink, delivery.path_id, wire, now_ms);
        }
        None
    }

    fn accept_teardown(&mut self, packet: &Packet, now_ms: u64) -> Option<SimEvent> {
        self.destination.as_ref()?;
        let acceptance =
            self.replay
                .accept(self.session_id, packet.header.sequence, Instant::now())?;
        if !matches!(
            acceptance,
            crate::multipath::Acceptance::First
                | crate::multipath::Acceptance::Newest
                | crate::multipath::Acceptance::OutOfOrder
        ) {
            return None;
        }
        self.last_activity_ms = now_ms;
        self.destination = None;
        self.replay.remove(self.session_id);
        self.stats.teardowns = self.stats.teardowns.saturating_add(1);
        Some(SimEvent::Teardown {
            session_id: self.session_id,
        })
    }

    pub fn expire(&mut self, now_ms: u64, idle_seconds: u64) -> bool {
        if self.destination.is_some()
            && now_ms.saturating_sub(self.last_activity_ms) > idle_seconds.saturating_mul(1000)
        {
            self.destination = None;
            self.replay.remove(self.session_id);
            self.stats.expired = self.stats.expired.saturating_add(1);
            return true;
        }
        false
    }

    pub fn rotate_rx(&mut self, key: [u8; 32]) {
        self.rx_keys.rotate(key);
    }

    pub fn rotate_tx(&mut self, key: [u8; 32]) {
        self.tx_keys.rotate(key);
    }

    fn record_error(&mut self, error: &EngineError) {
        if matches!(error.code.as_str(), "AuthenticationFailed" | "UnknownKey") {
            self.stats.auth_failures = self.stats.auth_failures.saturating_add(1);
        } else {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
        }
    }
}
