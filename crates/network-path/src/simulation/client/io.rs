//! Probe and downlink handling for the simulated authenticated client.

use super::SimClient;
use crate::config::ResourceLimits;
use crate::error::{EngineError, Result};
use crate::multipath::{Acceptance, PathMetrics};
use crate::protocol::{Direction, MessageType, Packet};
use crate::simulation::link::{DeterministicNetwork, SimDatagram, SimDirection};
use crate::simulation::tunnel::SimEvent;
use std::time::Instant;

impl SimClient {
    pub fn send_probe(
        &mut self,
        path_id: u16,
        now_ms: u64,
        network: &mut DeterministicNetwork,
        max_payload: usize,
    ) -> Result<Option<u64>> {
        if self.closed {
            return Err(EngineError::new("SessionClosed", "session is closed"));
        }
        if !self.established {
            return Err(EngineError::new(
                "SessionNotEstablished",
                "authenticated session setup is not complete",
            ));
        }
        if !self
            .manager
            .paths()
            .iter()
            .any(|path| path.config.path_id == path_id)
        {
            return Err(EngineError::new(
                "UnknownPath",
                "probe path is not configured",
            ));
        }
        let sequence = self.sequence.next_sequence()?;
        if !self.probe_book.begin(sequence, path_id, now_ms) {
            self.stats.probes_rate_limited = self.stats.probes_rate_limited.saturating_add(1);
            return Ok(None);
        }
        let packet = Packet::new(
            MessageType::Probe,
            self.session_id,
            sequence,
            path_id,
            now_ms,
            Vec::new(),
        );
        let wire = packet.seal(&self.tx_keys, Direction::ClientToPeer, max_payload)?;
        let _ = network.send(SimDirection::Uplink, path_id, wire, now_ms)?;
        self.stats.probes_sent = self.stats.probes_sent.saturating_add(1);
        Ok(Some(sequence))
    }

    pub fn handle_downlink(
        &mut self,
        delivery: SimDatagram,
        now_ms: u64,
        max_payload: usize,
        limits: &ResourceLimits,
    ) -> Option<SimEvent> {
        let packet = match Packet::open(
            &delivery.payload,
            &self.rx_keys,
            Direction::PeerToClient,
            now_ms,
            max_payload,
        ) {
            Ok(packet) => packet,
            Err(error) => {
                self.record_error(&error);
                return None;
            }
        };
        if packet.header.session_id != self.session_id
            || packet.header.path_id != delivery.path_id
            || self.closed
        {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        if !self.rx_initialized {
            if !self.rx_replay.create(self.session_id, Instant::now()) {
                self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
                return None;
            }
            self.rx_initialized = true;
        }
        let acceptance =
            self.rx_replay
                .accept(self.session_id, packet.header.sequence, Instant::now())?;
        if !matches!(
            acceptance,
            Acceptance::First | Acceptance::Newest | Acceptance::OutOfOrder
        ) {
            self.stats.duplicate_responses = self.stats.duplicate_responses.saturating_add(1);
            return None;
        }
        match packet.header.message_type {
            MessageType::Heartbeat => self.finish_setup(packet.header.sequence),
            MessageType::ProbeResponse => self.finish_probe(
                packet.header.path_id,
                packet.header.sequence,
                now_ms,
                limits,
            ),
            MessageType::Data => Some(SimEvent::DataReceived {
                path_id: delivery.path_id,
                bytes: packet.payload.len(),
            }),
            _ => {
                self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
                None
            }
        }
    }

    fn finish_setup(&mut self, sequence: u64) -> Option<SimEvent> {
        if self.established || self.pending_setup != Some(sequence) {
            return None;
        }
        self.established = true;
        Some(SimEvent::SessionEstablished {
            session_id: self.session_id,
        })
    }

    fn finish_probe(
        &mut self,
        path_id: u16,
        sequence: u64,
        now_ms: u64,
        limits: &ResourceLimits,
    ) -> Option<SimEvent> {
        let completion = self
            .probe_book
            .complete(sequence, now_ms, limits.probe_timeout_ms)?;
        if completion.0 != path_id {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        let rtt_ms = completion.1;
        if rtt_ms.is_some() {
            self.stats.probes_completed = self.stats.probes_completed.saturating_add(1);
        } else {
            self.stats.probes_failed = self.stats.probes_failed.saturating_add(1);
        }
        if self.manager.record_probe(path_id, rtt_ms, now_ms).is_err() {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        let metrics: PathMetrics = self
            .manager
            .paths()
            .iter()
            .find(|path| path.config.path_id == path_id)?
            .metrics
            .clone();
        Some(SimEvent::ProbeResult {
            path_id,
            rtt_ms,
            health: metrics.health,
            samples: metrics.samples,
            score_ms: metrics.score_ms,
        })
    }

    pub fn expire_probes(&mut self, now_ms: u64, limits: &ResourceLimits) -> Vec<SimEvent> {
        let expired = self.probe_book.expire(now_ms, limits.probe_timeout_ms);
        let mut events = Vec::new();
        for path_id in expired {
            self.stats.probes_failed = self.stats.probes_failed.saturating_add(1);
            if self.manager.record_probe(path_id, None, now_ms).is_err() {
                self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
                continue;
            }
            if let Some(metrics) = self
                .manager
                .paths()
                .iter()
                .find(|path| path.config.path_id == path_id)
                .map(|path| path.metrics.clone())
            {
                events.push(SimEvent::ProbeResult {
                    path_id,
                    rtt_ms: None,
                    health: metrics.health,
                    samples: metrics.samples,
                    score_ms: metrics.score_ms,
                });
            }
        }
        events
    }
}
