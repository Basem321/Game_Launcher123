//! Authenticated simulated client: sequencing, probing, scheduling, replay checks.

mod io;

use super::link::{DeterministicNetwork, SimDirection};
use super::tunnel::SendReport;
use crate::config::{PathConfig, ResourceLimits, SchedulingPolicy};
use crate::error::{EngineError, Result};
use crate::multipath::{DuplicationBudget, PathManager, ReplaySessions, SequenceManager};
use crate::probing::ProbeBook;
use crate::protocol::{Destination, Direction, Keyring, MessageType, Packet};

#[derive(Debug, Clone, Default)]
pub(super) struct ClientStats {
    pub setup_sent: u64,
    pub probes_sent: u64,
    pub probes_rate_limited: u64,
    pub probes_completed: u64,
    pub probes_failed: u64,
    pub duplicate_responses: u64,
    pub auth_failures: u64,
    pub invalid_packets: u64,
    pub data_sent: u64,
    pub copies_scheduled: u64,
    pub teardown_sent: u64,
}

pub(super) struct SimClient {
    pub session_id: u64,
    pub tx_keys: Keyring,
    pub rx_keys: Keyring,
    pub sequence: SequenceManager,
    pub manager: PathManager,
    pub probe_book: ProbeBook,
    pub budget: DuplicationBudget,
    pub rx_replay: ReplaySessions,
    pub rx_initialized: bool,
    pub pending_setup: Option<u64>,
    pub established: bool,
    pub closed: bool,
    pub stats: ClientStats,
}

impl SimClient {
    pub fn new(
        session_id: u64,
        tx_keys: Keyring,
        rx_keys: Keyring,
        paths: Vec<PathConfig>,
        policy: SchedulingPolicy,
        duplication_cap: usize,
        limits: &ResourceLimits,
    ) -> Result<Self> {
        Ok(Self {
            session_id,
            tx_keys,
            rx_keys,
            sequence: SequenceManager::default(),
            manager: PathManager::new(paths, policy, duplication_cap, limits.probe_interval_ms)?,
            probe_book: ProbeBook::new((limits.max_paths * 2).min(16), limits.max_probe_per_second),
            budget: DuplicationBudget::new(duplication_cap, limits.max_payload),
            rx_replay: ReplaySessions::new(limits.max_sessions, limits.dedup_window),
            rx_initialized: false,
            pending_setup: None,
            established: false,
            closed: false,
            stats: ClientStats::default(),
        })
    }

    pub fn establish(
        &mut self,
        path_id: u16,
        destination: Destination,
        now_ms: u64,
        network: &mut DeterministicNetwork,
        max_payload: usize,
    ) -> Result<()> {
        if self.closed {
            return Err(EngineError::new("SessionClosed", "session is closed"));
        }
        if self.established || self.pending_setup.is_some() {
            return Err(EngineError::new(
                "SessionAlreadyStarted",
                "session setup was already initiated",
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
                "setup path is not configured",
            ));
        }
        let payload = destination.encode()?;
        let sequence = self.sequence.next_sequence()?;
        let packet = Packet::new(
            MessageType::SessionSetup,
            self.session_id,
            sequence,
            path_id,
            now_ms,
            payload,
        );
        let wire = packet.seal(&self.tx_keys, Direction::ClientToPeer, max_payload)?;
        let scheduled = network.send(SimDirection::Uplink, path_id, wire, now_ms)?;
        if scheduled == 0 {
            return Err(EngineError::new(
                "SimulatedLoss",
                "session setup datagram was dropped by the simulated link",
            ));
        }
        self.pending_setup = Some(sequence);
        self.stats.setup_sent = self.stats.setup_sent.saturating_add(1);
        Ok(())
    }

    pub fn send_data(
        &mut self,
        payload: &[u8],
        now_ms: u64,
        network: &mut DeterministicNetwork,
        max_payload: usize,
    ) -> Result<SendReport> {
        if self.closed {
            return Err(EngineError::new("SessionClosed", "session is closed"));
        }
        if !self.established {
            return Err(EngineError::new(
                "SessionNotEstablished",
                "authenticated session setup is not complete",
            ));
        }
        if payload.len() > max_payload {
            return Err(EngineError::new(
                "InvalidLength",
                "payload exceeds the configured maximum",
            ));
        }
        let selected = self.manager.selected_paths(now_ms)?;
        if !self.budget.permits(selected.len(), payload.len()) {
            return Err(EngineError::new(
                "DuplicationLimit",
                "selected paths exceed the configured duplication budget",
            ));
        }
        let sequence = self.sequence.next_sequence()?;
        let mut copies = 0usize;
        for path_id in &selected {
            let packet = Packet::new(
                MessageType::Data,
                self.session_id,
                sequence,
                *path_id,
                now_ms,
                payload.to_vec(),
            );
            let wire = packet.seal(&self.tx_keys, Direction::ClientToPeer, max_payload)?;
            copies += network.send(SimDirection::Uplink, *path_id, wire, now_ms)?;
            if let Some(path) = self
                .manager
                .paths_mut()
                .iter_mut()
                .find(|path| path.config.path_id == *path_id)
            {
                path.record_data(now_ms);
            }
        }
        self.stats.data_sent = self.stats.data_sent.saturating_add(1);
        self.stats.copies_scheduled = self.stats.copies_scheduled.saturating_add(copies as u64);
        Ok(SendReport {
            sequence,
            selected_paths: selected,
            copies_scheduled: copies,
        })
    }

    pub fn teardown(
        &mut self,
        now_ms: u64,
        network: &mut DeterministicNetwork,
        max_payload: usize,
    ) -> Result<()> {
        if self.closed {
            return Err(EngineError::new(
                "SessionClosed",
                "session is already closed",
            ));
        }
        if !self.established {
            return Err(EngineError::new(
                "SessionNotEstablished",
                "no established session to tear down",
            ));
        }
        let path_id = self
            .manager
            .paths()
            .first()
            .map(|path| path.config.path_id)
            .ok_or_else(|| EngineError::new("UnknownPath", "no path is configured"))?;
        let sequence = self.sequence.next_sequence()?;
        let packet = Packet::new(
            MessageType::SessionTeardown,
            self.session_id,
            sequence,
            path_id,
            now_ms,
            Vec::new(),
        );
        let wire = packet.seal(&self.tx_keys, Direction::ClientToPeer, max_payload)?;
        let scheduled = network.send(SimDirection::Uplink, path_id, wire, now_ms)?;
        if scheduled == 0 {
            return Err(EngineError::new(
                "SimulatedLoss",
                "teardown datagram was dropped by the simulated link",
            ));
        }
        self.closed = true;
        self.established = false;
        self.pending_setup = None;
        self.stats.teardown_sent = self.stats.teardown_sent.saturating_add(1);
        let _ = self.rx_replay.remove(self.session_id);
        Ok(())
    }

    pub fn rotate_keys(&mut self, client_to_peer: [u8; 32], peer_to_client: [u8; 32]) {
        self.tx_keys.rotate(client_to_peer);
        self.rx_keys.rotate(peer_to_client);
    }

    fn record_error(&mut self, error: &EngineError) {
        if matches!(error.code.as_str(), "AuthenticationFailed" | "UnknownKey") {
            self.stats.auth_failures = self.stats.auth_failures.saturating_add(1);
        } else {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
        }
    }
}
