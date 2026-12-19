use super::link::LinkProfile;
use super::tunnel::{SimConfig, SimEvent, SimulatedTunnel};
use crate::config::{PathConfig, ResourceLimits, SchedulingPolicy};
use crate::error::{EngineError, Result};
use crate::protocol::{Direction, Keyring, MessageType, Packet};

pub(super) const KEY_C2P: [u8; 32] = [0x11; 32];
pub(super) const KEY_P2C: [u8; 32] = [0x22; 32];
pub(super) const SESSION: u64 = 0x1122_3344_5566_7788;

#[path = "tests/expiry.rs"]
mod expiry;
#[path = "tests/flow.rs"]
mod flow;
#[path = "tests/network.rs"]
mod network;
#[path = "tests/security.rs"]
mod security;

pub(super) fn link(latency_ms: u32, loss: u16, duplicate: u16) -> LinkProfile {
    LinkProfile {
        latency_ms,
        jitter_ms: 0,
        loss_per_mille: loss,
        duplicate_per_mille: duplicate,
    }
}

pub(super) fn path(id: u16) -> PathConfig {
    PathConfig {
        path_id: id,
        local_bind: format!("127.0.0.1:{}", 48_000 + id).parse().unwrap(),
        peer: format!("127.0.0.1:{}", 46_000 + id).parse().unwrap(),
    }
}

pub(super) fn config(
    seed: u64,
    links: Vec<(u16, LinkProfile)>,
    policy: SchedulingPolicy,
    duplication_cap: usize,
) -> SimConfig {
    SimConfig {
        seed,
        session_id: Some(SESSION),
        client_to_peer_key: KEY_C2P,
        peer_to_client_key: KEY_P2C,
        destination: "127.0.0.1:27015".parse().unwrap(),
        paths: links.iter().map(|(id, _)| path(*id)).collect(),
        links,
        policy,
        duplication_cap,
        limits: ResourceLimits::default(),
    }
}

pub(super) fn tunnel(
    seed: u64,
    links: Vec<(u16, LinkProfile)>,
    policy: SchedulingPolicy,
    duplication_cap: usize,
) -> SimulatedTunnel {
    SimulatedTunnel::new(config(seed, links, policy, duplication_cap)).unwrap()
}

/// Drives setup with the first path latency; returns all setup events.
pub(super) fn establish(tunnel: &mut SimulatedTunnel, latency_ms: u64) -> Result<Vec<SimEvent>> {
    tunnel.establish(1_000)?;
    let mut events = tunnel.pump(1_000)?;
    if latency_ms > 0 {
        events.extend(tunnel.pump(1_000 + latency_ms)?);
    }
    events.extend(tunnel.pump(1_000 + latency_ms * 2)?);
    Ok(events)
}

pub(super) fn probe_events(
    tunnel: &mut SimulatedTunnel,
    path_id: u16,
    start_ms: u64,
    latency_ms: u64,
) -> Result<Vec<SimEvent>> {
    let _ = tunnel.send_probe(path_id, start_ms)?;
    let mut events = tunnel.pump(start_ms)?;
    if latency_ms > 0 {
        events.extend(tunnel.pump(start_ms + latency_ms)?);
    }
    events.extend(tunnel.pump(start_ms + latency_ms * 2)?);
    Ok(events)
}

pub(super) fn has_event(events: &[SimEvent], predicate: impl Fn(&SimEvent) -> bool) -> bool {
    events.iter().any(predicate)
}

pub(super) fn seal_raw(
    key: [u8; 32],
    session_id: u64,
    sequence: u64,
    path_id: u16,
    timestamp_ms: u64,
    message_type: MessageType,
    payload: &[u8],
) -> Vec<u8> {
    let keys = Keyring::new(key);
    Packet::new(
        message_type,
        session_id,
        sequence,
        path_id,
        timestamp_ms,
        payload.to_vec(),
    )
    .seal(&keys, Direction::ClientToPeer, 1_200)
    .unwrap()
}

pub(super) fn expect_error(result: Result<impl Sized>, code: &str) {
    let error: EngineError = result.err().expect("operation should fail");
    assert_eq!(error.code, code);
}
