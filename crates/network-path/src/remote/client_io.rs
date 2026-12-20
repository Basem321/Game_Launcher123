//! Probe, forwarding, echo, and receive handling for `RemoteClient`.

use super::session::{remaining_timeout, unix_ms, RemoteClient};
use crate::error::{EngineError, Result};
use crate::multipath::Acceptance;
use crate::protocol::{Destination, Direction, MessageType, Packet};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

impl RemoteClient {
    /// Sends an RNP1 probe and measures the authenticated echo round trip.
    pub fn probe(&mut self, timeout: Duration) -> Result<f64> {
        let sent_ms = unix_ms();
        let sequence = self.tx_sequence.next_sequence()?;
        let mut token = [0u8; 8];
        getrandom::fill(&mut token)
            .map_err(|_| EngineError::new("RandomnessFailed", "OS randomness was unavailable"))?;
        let mut payload = Vec::with_capacity(16);
        payload.extend_from_slice(&sent_ms.to_be_bytes());
        payload.extend_from_slice(&token);
        let frame = Packet::new(
            MessageType::Probe,
            self.keys.session_id,
            sequence,
            self.path_id,
            sent_ms,
            payload.clone(),
        )
        .seal(&self.tx_keys, Direction::ClientToPeer, self.max_payload)?;
        let started = Instant::now();
        self.socket
            .send(&frame)
            .map_err(|error| EngineError::io("send relay probe", &error))?;
        let deadline = started + timeout;
        let mut buffer = [0u8; 2048];
        loop {
            let remaining = remaining_timeout(deadline, timeout)?;
            self.socket
                .set_read_timeout(Some(remaining))
                .map_err(|error| EngineError::io("configure relay read timeout", &error))?;
            let size = match self.socket.recv(&mut buffer) {
                Ok(size) => size,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Err(EngineError::new(
                        "ProbeTimeout",
                        "relay probe echo timed out",
                    ))
                }
                Err(error) => return Err(EngineError::io("receive relay probe", &error)),
            };
            let opened = Packet::open(
                &buffer[..size],
                &self.rx_keys,
                Direction::PeerToClient,
                unix_ms(),
                self.max_payload,
            );
            let Ok(packet) = opened else {
                continue;
            };
            if !accepted_replay(&mut self.rx_replay, packet.header.sequence) {
                continue;
            }
            if packet.header.message_type == MessageType::Data {
                if self.pending_data.len() < 256 {
                    self.pending_data.push_back(packet.payload);
                }
                continue;
            }
            if packet.header.message_type == MessageType::ProbeResponse
                && packet.header.path_id == self.path_id
                && packet.payload == payload
            {
                return Ok(started.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }

    /// Sends SessionSetup for a relay-forwarded UDP destination.
    pub fn set_destination(&mut self, destination: SocketAddr) -> Result<()> {
        if destination.port() == 0
            || destination.ip().is_unspecified()
            || destination.ip().is_multicast()
        {
            return Err(EngineError::invalid(
                "relay destination must be a specified unicast endpoint",
            ));
        }
        let payload = Destination::from_socket(destination).encode()?;
        if payload.len() > self.max_payload {
            return Err(EngineError::invalid(
                "relay command payload exceeds configured max_payload",
            ));
        }
        let sent_ms = unix_ms();
        let sequence = self.tx_sequence.next_sequence()?;
        let frame = Packet::new(
            MessageType::SessionSetup,
            self.keys.session_id,
            sequence,
            self.path_id,
            sent_ms,
            payload,
        )
        .seal(&self.tx_keys, Direction::ClientToPeer, self.max_payload)?;
        self.socket
            .send(&frame)
            .map_err(|error| EngineError::io("send relay session setup", &error))?;
        self.destination = Some(destination);
        Ok(())
    }

    pub fn send_data(&mut self, payload: &[u8]) -> Result<()> {
        if self.destination.is_none() {
            return Err(EngineError::new(
                "DestinationNotSet",
                "SessionSetup must precede relay data",
            ));
        }
        if payload.len() > self.max_payload {
            return Err(EngineError::invalid(
                "relay data payload exceeds configured max_payload",
            ));
        }
        let sent_ms = unix_ms();
        let sequence = self.tx_sequence.next_sequence()?;
        let frame = Packet::new(
            MessageType::Data,
            self.keys.session_id,
            sequence,
            self.path_id,
            sent_ms,
            payload.to_vec(),
        )
        .seal(&self.tx_keys, Direction::ClientToPeer, self.max_payload)?;
        let _ = self
            .socket
            .send(&frame)
            .map_err(|error| EngineError::io("send relay data", &error))?;
        Ok(())
    }

    /// Waits for a relay-forwarded response equal to `expected`.
    pub fn await_echo(&mut self, expected: &[u8], timeout: Duration) -> Result<f64> {
        let started = Instant::now();
        let deadline = started + timeout;
        let mut buffer = [0u8; 2048];
        loop {
            let remaining = remaining_timeout(deadline, timeout)?;
            self.socket
                .set_read_timeout(Some(remaining))
                .map_err(|error| EngineError::io("configure relay read timeout", &error))?;
            let size = match self.socket.recv(&mut buffer) {
                Ok(size) => size,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Err(EngineError::new("DataTimeout", "relay data echo timed out"))
                }
                Err(error) => return Err(EngineError::io("receive relay data", &error)),
            };
            let opened = Packet::open(
                &buffer[..size],
                &self.rx_keys,
                Direction::PeerToClient,
                unix_ms(),
                self.max_payload,
            );
            let Ok(packet) = opened else {
                continue;
            };
            if !accepted_replay(&mut self.rx_replay, packet.header.sequence) {
                continue;
            }
            if packet.header.message_type == MessageType::Data && packet.payload == expected {
                return Ok(started.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }

    pub fn echo(&mut self, payload: &[u8], timeout: Duration) -> Result<f64> {
        self.send_data(payload)?;
        self.await_echo(payload, timeout)
    }

    /// Waits up to `timeout` for one authenticated Data payload from the
    /// relay. Returns `Ok(None)` on timeout; invalid or replayed packets are
    /// ignored. Used by the steering helper to pump relayed game datagrams.
    pub fn recv_data(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>> {
        if let Some(payload) = self.pending_data.pop_front() {
            return Ok(Some(payload));
        }
        let started = Instant::now();
        let deadline = started + timeout;
        let mut buffer = [0u8; 2048];
        loop {
            let remaining = match remaining_timeout(deadline, timeout) {
                Ok(remaining) => remaining,
                Err(_) => return Ok(None),
            };
            self.socket
                .set_read_timeout(Some(remaining))
                .map_err(|error| EngineError::io("configure relay data read timeout", &error))?;
            let size = match self.socket.recv(&mut buffer) {
                Ok(size) => size,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(None)
                }
                Err(error) => return Err(EngineError::io("receive relay data", &error)),
            };
            let opened = Packet::open(
                &buffer[..size],
                &self.rx_keys,
                Direction::PeerToClient,
                unix_ms(),
                self.max_payload,
            );
            let Ok(packet) = opened else {
                continue;
            };
            if !accepted_replay(&mut self.rx_replay, packet.header.sequence) {
                continue;
            }
            if packet.header.message_type == MessageType::Data {
                return Ok(Some(packet.payload));
            }
        }
    }
}

fn accepted_replay(replay: &mut crate::multipath::ReplayWindow, sequence: u64) -> bool {
    matches!(
        replay.accept(sequence),
        Acceptance::First | Acceptance::Newest | Acceptance::OutOfOrder
    )
}
