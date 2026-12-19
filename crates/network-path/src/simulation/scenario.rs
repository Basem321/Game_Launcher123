//! Self-contained deterministic reference scenario used by the UI and benchmarks.

use super::link::LinkProfile;
use super::tunnel::{SimConfig, SimEvent, SimStats, SimulatedTunnel};
use crate::config::{PathConfig, ResourceLimits, SchedulingPolicy};
use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};

pub const REFERENCE_NOTE: &str =
    "deterministic loopback simulation only; no OS sockets, DNS, routes, or game traffic";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationSummary {
    pub seed: u64,
    pub policy: SchedulingPolicy,
    pub session_id: u64,
    pub path_ids: Vec<u16>,
    pub selected_paths: Vec<u16>,
    pub healthy_paths: usize,
    pub forwarded_messages: usize,
    pub forwarded_bytes: usize,
    pub events: Vec<SimEvent>,
    pub stats: SimStats,
    pub note: String,
}

pub fn run_reference_scenario(seed: u64, policy: SchedulingPolicy) -> Result<SimulationSummary> {
    let p1 = PathConfig {
        path_id: 1,
        local_bind: "127.0.0.1:47011".parse().expect("static loopback endpoint"),
        peer: "127.0.0.1:47001".parse().expect("static loopback endpoint"),
    };
    let p2 = PathConfig {
        path_id: 2,
        local_bind: "127.0.0.1:47012".parse().expect("static loopback endpoint"),
        peer: "127.0.0.1:47002".parse().expect("static loopback endpoint"),
    };
    let link1 = LinkProfile {
        latency_ms: 20,
        ..Default::default()
    };
    let link2 = LinkProfile {
        latency_ms: 45,
        ..Default::default()
    };
    let config = SimConfig {
        seed,
        session_id: Some(derive_nonzero_id(seed)),
        client_to_peer_key: derive_key(seed, 1),
        peer_to_client_key: derive_key(seed, 2),
        destination: "127.0.0.1:27015".parse().expect("static destination"),
        paths: vec![p1, p2],
        links: vec![(1, link1), (2, link2)],
        policy,
        duplication_cap: 2,
        limits: ResourceLimits::default(),
    };
    let mut tunnel = SimulatedTunnel::new(config)?;
    let mut events = Vec::new();
    tunnel.establish(1_000)?;
    events.extend(tunnel.pump(1_000)?);
    events.extend(tunnel.pump(1_020)?);
    events.extend(tunnel.pump(1_040)?);
    for round in 0..3u64 {
        let base = 1_200 + round * 1_000;
        probe_round(&mut tunnel, 1, base, 20, &mut events)?;
        probe_round(&mut tunnel, 2, base + 5, 45, &mut events)?;
    }
    let selection_time = 3_500;
    let healthy_paths = tunnel.healthy_paths(selection_time);
    let report = tunnel.send_data(b"simulated-payload-01", selection_time)?;
    events.extend(tunnel.pump(selection_time)?);
    events.extend(tunnel.pump(selection_time + 100)?);
    let second = tunnel.send_data(b"simulated-payload-02", selection_time + 120)?;
    events.extend(tunnel.pump(selection_time + 120)?);
    events.extend(tunnel.pump(selection_time + 250)?);
    events.extend(tunnel.pump(selection_time + 300)?);
    tunnel.teardown(selection_time + 400)?;
    events.extend(tunnel.pump(selection_time + 400)?);
    events.extend(tunnel.pump(selection_time + 500)?);
    let stats = tunnel.stats();
    let _ = second;
    Ok(SimulationSummary {
        seed,
        policy,
        session_id: tunnel.session_id(),
        path_ids: tunnel
            .paths()
            .iter()
            .map(|path| path.config.path_id)
            .collect(),
        selected_paths: report.selected_paths,
        healthy_paths,
        forwarded_messages: tunnel.forwarded().len(),
        forwarded_bytes: tunnel.forwarded().iter().map(Vec::len).sum(),
        events,
        stats,
        note: REFERENCE_NOTE.into(),
    })
}

fn probe_round(
    tunnel: &mut SimulatedTunnel,
    path_id: u16,
    start_ms: u64,
    latency_ms: u64,
    events: &mut Vec<SimEvent>,
) -> Result<()> {
    let sequence = tunnel
        .send_probe(path_id, start_ms)?
        .ok_or_else(|| EngineError::new("ProbeRateLimited", "scenario probe was rate limited"))?;
    let _ = sequence;
    events.extend(tunnel.pump(start_ms)?);
    events.extend(tunnel.pump(start_ms + latency_ms)?);
    events.extend(tunnel.pump(start_ms + latency_ms * 2)?);
    Ok(())
}

fn derive_nonzero_id(seed: u64) -> u64 {
    let mixed = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(17) ^ 0x524e_5031_0000_0001;
    if mixed == 0 {
        1
    } else {
        mixed
    }
}

fn derive_key(seed: u64, domain: u8) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut state = seed ^ u64::from(domain).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for chunk in out.chunks_mut(8) {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        chunk.copy_from_slice(&state.to_be_bytes());
    }
    out
}
