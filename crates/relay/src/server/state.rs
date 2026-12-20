//! Mutable relay state: admission, sessions, expiry, and upstream pumping.

use super::packets;
use super::{Outbound, RelayServer, RelayStats};
use crate::rate::TokenBucket;
use radial_network_path::multipath::{ReplayWindow, SequenceManager};
use radial_network_path::protocol::Keyring;
use radial_network_path::remote::SessionKeys;
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const REPLAY_TTL: Duration = Duration::from_secs(70);
const MAX_REPLAY_ENTRIES: usize = 4096;

pub struct Session {
    pub client_addr: SocketAddr,
    pub client_public: [u8; 32],
    pub session_id: u64,
    pub rx_keys: Keyring,
    pub tx_keys: Keyring,
    pub rx_replay: ReplayWindow,
    pub tx_sequence: SequenceManager,
    pub inbound_limit: TokenBucket,
    pub outbound_limit: TokenBucket,
    pub upstream: Option<UdpSocket>,
    pub destination: Option<SocketAddr>,
    pub path_id: u16,
    pub last_activity: Instant,
}

impl Session {
    fn new(
        client_addr: SocketAddr,
        client_public: [u8; 32],
        session_id: u64,
        keys: SessionKeys,
        packets_per_second: u32,
        now: Instant,
        now_ms: u64,
    ) -> Self {
        Self {
            client_addr,
            client_public,
            session_id,
            rx_keys: Keyring::new(keys.client_to_relay),
            tx_keys: Keyring::new(keys.relay_to_client),
            rx_replay: ReplayWindow::new(1024),
            tx_sequence: SequenceManager::default(),
            inbound_limit: TokenBucket::new(packets_per_second, now_ms),
            outbound_limit: TokenBucket::new(packets_per_second, now_ms),
            upstream: None,
            destination: None,
            path_id: 1,
            last_activity: now,
        }
    }
}

pub struct Engine {
    pub(crate) server: RelayServer,
    pub(crate) sessions: HashMap<u64, Session>,
    pub(crate) handshake_replay: HashMap<([u8; 32], u64), Instant>,
    pub(crate) client_handshakes: HashMap<[u8; 32], TokenBucket>,
    pub(crate) stats: RelayStats,
    pub(crate) last_maintenance: Instant,
}

impl Engine {
    pub(crate) fn new(server: RelayServer, now: Instant) -> Self {
        Self {
            server,
            sessions: HashMap::new(),
            handshake_replay: HashMap::new(),
            client_handshakes: HashMap::new(),
            stats: RelayStats::default(),
            last_maintenance: now,
        }
    }

    pub(crate) fn handle_datagram(
        &mut self,
        source: SocketAddr,
        packet: &[u8],
    ) -> Option<Outbound> {
        if packet.len() < 4 {
            self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
            return None;
        }
        let now = Instant::now();
        let now_ms = unix_ms();
        match &packet[..4] {
            b"RLH1" => self.handle_handshake(source, packet, now, now_ms),
            b"RNP1" => packets::handle_packet(self, source, packet, now, now_ms),
            _ => {
                self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
                None
            }
        }
    }

    fn handle_handshake(
        &mut self,
        source: SocketAddr,
        packet: &[u8],
        now: Instant,
        now_ms: u64,
    ) -> Option<Outbound> {
        let parsed = match radial_network_path::remote::parse_request(packet) {
            Ok(parsed) => parsed,
            Err(_) => {
                self.stats.invalid_packets = self.stats.invalid_packets.saturating_add(1);
                return None;
            }
        };
        if radial_network_path::remote::validate_clock(parsed.timestamp_ms, now_ms).is_err() {
            self.stats.rejected_handshakes = self.stats.rejected_handshakes.saturating_add(1);
            return None;
        }
        if !self.server.clients.contains_key(&parsed.client_public) {
            self.stats.unauthorized_handshakes =
                self.stats.unauthorized_handshakes.saturating_add(1);
            return None;
        }
        let handshake_rps = self.server.config.handshake_requests_per_second;
        let limiter = self
            .client_handshakes
            .entry(parsed.client_public)
            .or_insert_with(|| TokenBucket::new(handshake_rps, now_ms));
        if !limiter.allow(now_ms) {
            self.stats.rate_limited = self.stats.rate_limited.saturating_add(1);
            return None;
        }
        self.handshake_replay
            .retain(|_, seen| now.saturating_duration_since(*seen) < REPLAY_TTL);
        let replay_key = (parsed.client_public, parsed.session_id);
        if self.handshake_replay.contains_key(&replay_key) {
            self.stats.handshake_replays = self.stats.handshake_replays.saturating_add(1);
            return None;
        }
        if self.handshake_replay.len() >= MAX_REPLAY_ENTRIES {
            self.stats.rejected_handshakes = self.stats.rejected_handshakes.saturating_add(1);
            return None;
        }
        if self.sessions.contains_key(&parsed.session_id) {
            self.stats.rejected_handshakes = self.stats.rejected_handshakes.saturating_add(1);
            return None;
        }
        let per_client = self
            .sessions
            .values()
            .filter(|session| session.client_public == parsed.client_public)
            .count();
        if self.sessions.len() >= self.server.config.max_sessions
            || per_client >= self.server.config.max_sessions_per_client
        {
            self.stats.rate_limited = self.stats.rate_limited.saturating_add(1);
            return None;
        }
        let accepted = match radial_network_path::remote::handshake::accept_request(
            packet,
            &parsed,
            &self.server.current,
            now_ms,
        ) {
            Ok(accepted) => accepted,
            Err(_) => match self.server.previous.as_ref() {
                Some(previous) => match radial_network_path::remote::handshake::accept_request(
                    packet, &parsed, previous, now_ms,
                ) {
                    Ok(accepted) => accepted,
                    Err(_) => {
                        self.stats.rejected_handshakes =
                            self.stats.rejected_handshakes.saturating_add(1);
                        return None;
                    }
                },
                None => {
                    self.stats.rejected_handshakes =
                        self.stats.rejected_handshakes.saturating_add(1);
                    return None;
                }
            },
        };
        self.handshake_replay.insert(replay_key, now);
        let session = Session::new(
            source,
            parsed.client_public,
            parsed.session_id,
            accepted.keys,
            self.server.config.client_packets_per_second,
            now,
            now_ms,
        );
        self.sessions.insert(session.session_id, session);
        self.stats.accepted_handshakes = self.stats.accepted_handshakes.saturating_add(1);
        self.stats.active_sessions = self.sessions.len();
        Some(Outbound {
            addr: source,
            bytes: accepted.response,
        })
    }
}

pub fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or(1)
        .max(1)
}
