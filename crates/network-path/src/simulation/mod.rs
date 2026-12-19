//! Deterministic loopback-only peer and lossy network simulation.
//! No OS sockets, drivers, route changes, or game-process interaction occur here.

mod client;
mod link;
mod peer;
mod scenario;
mod tunnel;

pub use link::{
    DeterministicNetwork, LinkProfile, NetworkStats, SimDatagram, SimDirection, MAX_SIM_PATHS,
    MAX_SIM_QUEUE,
};
pub use scenario::{run_reference_scenario, SimulationSummary, REFERENCE_NOTE};
pub use tunnel::{SendReport, SimConfig, SimEvent, SimStats, SimulatedTunnel};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
