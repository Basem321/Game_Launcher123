//! Authenticated RNP1 packet processing and per-session forwarding.

use super::state::Engine;
use super::Outbound;
use radial_network_path::multipath::Acceptance;
use radial_network_path::protocol::{Destination, Direction, Header, MessageType, Packet};
use std::net::{SocketAddr, UdpSocket};
use std::time::Instant;

pub(super) fn handle_packet(
    engine: &mut Engine,
    source: SocketAddr,
    packet: &[u8],
    now: Instant,
    now_ms: u64,
) -> Option<Outbound> {
    let max_payload = engine.server.config.max_payload;
    let header = match Header::decode(packet, max_payload) {
        Ok(header) => header,
        Err(_) => {
            engine.stats.invalid_packets = engine.stats.invalid_packets.saturating_add(1);
            return None;
        }
    };
    let session_id = header.session_id;
    let Some(session) = engine.sessions.get_mut(&session_id) else {
        engine.stats.invalid_packets = engine.stats.invalid_packets.saturating_add(1);
        return None;
    };
    if session.client_addr != source {
        engine.stats.invalid_packets = engine.stats.invalid_packets.saturating_add(1);
        return None;
    }
    if !session.inbound_limit.allow(now_ms) {
        engine.stats.rate_limited = engine.stats.rate_limited.saturating_add(1);
        return None;
    }
    let opened = match Packet::open(
        packet,
        &session.rx_keys,
        Direction::ClientToPeer,
        now_ms,
        max_payload,
    ) {
        Ok(opened) => opened,
        Err(_) => {
            engine.stats.authentication_failures =
                engine.stats.authentication_failures.saturating_add(1);
            return None;
        }
    };
    let accepted = matches!(
        session.rx_replay.accept(opened.header.sequence),
        Acceptance::First | Acceptance::Newest | Acceptance::OutOfOrder
    );
    if !accepted {
        engine.stats.replay_dropped = engine.stats.replay_dropped.saturating_add(1);
        return None;
    }
    session.last_activity = now;
    engine.stats.authenticated_packets = engine.stats.authenticated_packets.saturating_add(1);
    let message_type = opened.header.message_type;
    let path_id = opened.header.path_id;
    let payload = opened.payload;

    match message_type {
        MessageType::Probe => handle_probe(engine, source, session_id, path_id, payload, now_ms),
        MessageType::SessionSetup => {
            handle_setup(engine, session_id, path_id, &payload);
            None
        }
        MessageType::Data => {
            let send_result = engine
                .sessions
                .get_mut(&session_id)
                .and_then(|session| session.upstream.as_ref())
                .map(|upstream| upstream.send(&payload));
            match send_result {
                None => {
                    engine.stats.no_destination_dropped =
                        engine.stats.no_destination_dropped.saturating_add(1);
                }
                Some(Ok(_)) => {
                    engine.stats.data_forwarded = engine.stats.data_forwarded.saturating_add(1);
                }
                Some(Err(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    engine.stats.rate_limited = engine.stats.rate_limited.saturating_add(1);
                }
                Some(Err(_)) => {
                    engine.stats.socket_errors = engine.stats.socket_errors.saturating_add(1);
                }
            }
            None
        }
        MessageType::SessionTeardown => {
            engine.sessions.remove(&session_id);
            engine.stats.active_sessions = engine.sessions.len();
            None
        }
        MessageType::Heartbeat | MessageType::PathHealth | MessageType::ProbeResponse => None,
    }
}

fn handle_probe(
    engine: &mut Engine,
    source: SocketAddr,
    session_id: u64,
    path_id: u16,
    payload: Vec<u8>,
    now_ms: u64,
) -> Option<Outbound> {
    let session = engine.sessions.get_mut(&session_id)?;
    let max_payload = engine.server.config.max_payload;
    let sequence = match session.tx_sequence.next_sequence() {
        Ok(sequence) => sequence,
        Err(_) => {
            engine.stats.socket_errors = engine.stats.socket_errors.saturating_add(1);
            return None;
        }
    };
    let bytes = Packet::new(
        MessageType::ProbeResponse,
        session_id,
        sequence,
        path_id,
        now_ms,
        payload,
    )
    .seal(&session.tx_keys, Direction::PeerToClient, max_payload);
    match bytes {
        Ok(bytes) => {
            engine.stats.probes = engine.stats.probes.saturating_add(1);
            Some(Outbound {
                addr: source,
                bytes,
            })
        }
        Err(_) => {
            engine.stats.socket_errors = engine.stats.socket_errors.saturating_add(1);
            None
        }
    }
}

fn handle_setup(engine: &mut Engine, session_id: u64, path_id: u16, payload: &[u8]) {
    let destination = match Destination::decode(payload) {
        Ok((destination, _)) => destination,
        Err(_) => {
            engine.stats.invalid_packets = engine.stats.invalid_packets.saturating_add(1);
            return;
        }
    };
    let Some(addr) = engine.server.policy.allow(&destination) else {
        engine.stats.blocked_destinations = engine.stats.blocked_destinations.saturating_add(1);
        return;
    };
    let upstream = match make_upstream(addr) {
        Ok(upstream) => upstream,
        Err(_) => {
            engine.stats.socket_errors = engine.stats.socket_errors.saturating_add(1);
            return;
        }
    };
    let Some(session) = engine.sessions.get_mut(&session_id) else {
        return;
    };
    session.upstream = Some(upstream);
    session.destination = Some(addr);
    session.path_id = path_id;
    engine.stats.setups = engine.stats.setups.saturating_add(1);
}

fn make_upstream(destination: SocketAddr) -> std::io::Result<UdpSocket> {
    let bind = if destination.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(bind)?;
    socket.set_nonblocking(true)?;
    socket.connect(destination)?;
    Ok(socket)
}
