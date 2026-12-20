//! Bounded upstream receive, session expiry, stats publishing, and shutdown.

use super::state::{unix_ms, Engine, REPLAY_TTL};
use super::{Outbound, RelayStats};
use radial_network_path::protocol::{Direction, MessageType, Packet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

impl Engine {
    pub fn pump_upstream(&mut self) -> Vec<Outbound> {
        let now_ms = unix_ms();
        let max_payload = self.server.config.max_payload;
        let Self {
            sessions, stats, ..
        } = self;
        let mut outbound = Vec::new();
        let mut buffer = [0u8; 2048];
        for session in sessions.values_mut() {
            let Some(upstream) = session.upstream.as_ref() else {
                continue;
            };
            for _ in 0..32 {
                if outbound.len() >= 256 {
                    return outbound;
                }
                match upstream.recv(&mut buffer) {
                    Ok(size) if size <= max_payload => {
                        if !session.outbound_limit.allow(now_ms) {
                            stats.rate_limited = stats.rate_limited.saturating_add(1);
                            break;
                        }
                        let Ok(sequence) = session.tx_sequence.next_sequence() else {
                            stats.socket_errors = stats.socket_errors.saturating_add(1);
                            break;
                        };
                        let frame = Packet::new(
                            MessageType::Data,
                            session.session_id,
                            sequence,
                            session.path_id,
                            now_ms,
                            buffer[..size].to_vec(),
                        )
                        .seal(
                            &session.tx_keys,
                            Direction::PeerToClient,
                            max_payload,
                        );
                        match frame {
                            Ok(bytes) => {
                                stats.data_returned = stats.data_returned.saturating_add(1);
                                outbound.push(Outbound {
                                    addr: session.client_addr,
                                    bytes,
                                });
                            }
                            Err(_) => {
                                stats.socket_errors = stats.socket_errors.saturating_add(1);
                                break;
                            }
                        }
                    }
                    Ok(_) => {
                        stats.oversized_dropped = stats.oversized_dropped.saturating_add(1);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        stats.socket_errors = stats.socket_errors.saturating_add(1);
                        break;
                    }
                }
            }
        }
        outbound
    }

    pub fn maintenance(&mut self, now: Instant) {
        if now.saturating_duration_since(self.last_maintenance) < Duration::from_millis(250) {
            return;
        }
        self.last_maintenance = now;
        let idle = Duration::from_secs(self.server.config.session_idle_seconds);
        let before = self.sessions.len();
        self.sessions
            .retain(|_, session| now.saturating_duration_since(session.last_activity) < idle);
        let removed = before.saturating_sub(self.sessions.len());
        self.stats.expired_sessions = self.stats.expired_sessions.saturating_add(removed as u64);
        self.handshake_replay
            .retain(|_, seen| now.saturating_duration_since(*seen) < REPLAY_TTL);
        self.stats.active_sessions = self.sessions.len();
    }

    pub fn publish(&self, shared: &Arc<Mutex<RelayStats>>) {
        let mut stats = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *stats = self.stats.clone();
        stats.active_sessions = self.sessions.len();
    }

    pub fn shutdown(&mut self) {
        self.sessions.clear();
        self.stats.active_sessions = 0;
    }
}
