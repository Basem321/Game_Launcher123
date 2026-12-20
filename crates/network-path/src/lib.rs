//! User-mode, explicit-integration UDP relay and network-path primitives.
//! No packet interception, game-process access, kernel drivers, or Guard policy.

pub mod adapters;
pub mod capability;
pub mod config;
pub mod error;
pub mod multipath;
pub mod probing;
pub mod protocol;
pub mod relay;
pub mod remote;
pub mod routes;
pub mod simulation;
pub mod telemetry;

pub use capability::{CapabilityReport, IntegrationSupport};
pub use config::{EngineConfig, GameIntegrationProfile, IntegrationKind, RelayProfile};
pub use error::{EngineError, Result};
pub use relay::{LocalUdpRelay, RelaySessionStats};
pub use telemetry::{EngineDiagnostics, EngineMode};

#[cfg(test)]
mod mod_tests;
