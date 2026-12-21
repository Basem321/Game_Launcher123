//! Read-only Windows network adapter diagnostics.
//! No packet interception, game-process access, kernel drivers, routes,
//! relays, or Guard policy.

pub mod adapters;
pub mod error;

pub use error::{EngineError, Result};
