//! Blocking authenticated relay client: construction and session lifecycle.

use super::handshake::{build_request, complete_response, ClientHandshakeState};
use super::identity::{ClientIdentity, SessionKeys};
use crate::error::{EngineError, Result};
use crate::multipath::{ReplayWindow, SequenceManager};
use crate::protocol::{random_session_id, Direction, Keyring, MessageType, Packet};
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_MAX_PAYLOAD: usize = 1200;

pub struct RemoteClient {
    pub(super) socket: UdpSocket,
    pub(super) server_public: [u8; 32],
    pub(super) keys: SessionKeys,
    pub(super) tx_keys: Keyring,
    pub(super) rx_keys: Keyring,
    pub(super) tx_sequence: SequenceManager,
    pub(super) rx_replay: ReplayWindow,
    pub(super) destination: Option<SocketAddr>,
    pub(super) path_id: u16,
    pub(super) max_payload: usize,
    pub(super) pending_data: std::collections::VecDeque<Vec<u8>>,
}

impl RemoteClient {
    pub fn connect(
        identity: ClientIdentity,
        server_public: [u8; 32],
        relay_addr: SocketAddr,
        timeout: Duration,
    ) -> Result<Self> {
        validate_endpoint(relay_addr)?;
        let bind: SocketAddr = if relay_addr.is_ipv4() {
            "0.0.0.0:0".parse().expect("static bind")
        } else {
            "[::]:0".parse().expect("static bind")
        };
        let socket =
            UdpSocket::bind(bind).map_err(|error| EngineError::io("bind relay client", &error))?;
        socket
            .connect(relay_addr)
            .map_err(|error| EngineError::io("connect relay client", &error))?;
        let session_id = random_session_id()?;
        let started = Instant::now();
        let (state, request) = build_request(&identity, &server_public, session_id, unix_ms())?;
        socket
            .send(&request)
            .map_err(|error| EngineError::io("send handshake request", &error))?;
        let keys = await_response(&socket, &state, &identity, &server_public, started, timeout)?;
        Ok(Self::from_keys(
            socket,
            server_public,
            keys,
            DEFAULT_MAX_PAYLOAD,
        ))
    }

    fn from_keys(
        socket: UdpSocket,
        server_public: [u8; 32],
        keys: SessionKeys,
        max_payload: usize,
    ) -> Self {
        let tx_keys = Keyring::new(keys.client_to_relay);
        let rx_keys = Keyring::new(keys.relay_to_client);
        Self {
            socket,
            server_public,
            keys,
            tx_keys,
            rx_keys,
            tx_sequence: SequenceManager::default(),
            rx_replay: ReplayWindow::new(1024),
            destination: None,
            path_id: 1,
            max_payload,
            pending_data: std::collections::VecDeque::new(),
        }
    }

    pub fn session_id(&self) -> u64 {
        self.keys.session_id
    }

    pub fn relay_addr(&self) -> Result<SocketAddr> {
        self.socket
            .peer_addr()
            .map_err(|error| EngineError::io("read relay peer address", &error))
    }

    pub fn destination(&self) -> Option<SocketAddr> {
        self.destination
    }

    pub fn server_public(&self) -> [u8; 32] {
        self.server_public
    }

    pub fn close(&mut self) {
        if let Ok(sequence) = self.tx_sequence.next_sequence() {
            if let Ok(frame) = Packet::new(
                MessageType::SessionTeardown,
                self.keys.session_id,
                sequence,
                self.path_id,
                unix_ms(),
                Vec::new(),
            )
            .seal(&self.tx_keys, Direction::ClientToPeer, self.max_payload)
            {
                let _ = self.socket.send(&frame);
            }
        }
    }
}

fn await_response(
    socket: &UdpSocket,
    state: &ClientHandshakeState,
    identity: &ClientIdentity,
    server_public: &[u8; 32],
    started: Instant,
    timeout: Duration,
) -> Result<SessionKeys> {
    let deadline = started + timeout;
    let mut buffer = [0u8; 2048];
    let mut last_error = None;
    loop {
        let remaining = match remaining_timeout(deadline, timeout) {
            Ok(remaining) => remaining,
            Err(_) => {
                return Err(last_error.unwrap_or_else(|| {
                    EngineError::new("HandshakeTimeout", "relay handshake timed out")
                }))
            }
        };
        socket
            .set_read_timeout(Some(remaining))
            .map_err(|error| EngineError::io("configure handshake timeout", &error))?;
        let size = match socket.recv(&mut buffer) {
            Ok(size) => size,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err(last_error.unwrap_or_else(|| {
                    EngineError::new("HandshakeTimeout", "relay handshake timed out")
                }))
            }
            Err(error) => return Err(EngineError::io("receive handshake response", &error)),
        };
        match complete_response(state, identity, server_public, &buffer[..size], unix_ms()) {
            Ok(keys) => return Ok(keys),
            Err(error) => last_error = Some(error),
        }
    }
}

pub(super) fn remaining_timeout(deadline: Instant, fallback: Duration) -> Result<Duration> {
    let now = Instant::now();
    if now >= deadline {
        return Err(EngineError::new("Timeout", "operation timed out"));
    }
    Ok(deadline
        .saturating_duration_since(now)
        .min(fallback)
        .max(Duration::from_millis(1)))
}

pub(super) fn validate_endpoint(addr: SocketAddr) -> Result<()> {
    if addr.port() == 0 || addr.ip().is_unspecified() || addr.ip().is_multicast() {
        return Err(EngineError::invalid(
            "relay endpoint must be a specified unicast address with a nonzero port",
        ));
    }
    Ok(())
}

pub(super) fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(1)
        .max(1)
}
