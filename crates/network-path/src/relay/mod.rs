//! Explicit local UDP relay, bounded sessions, SOCKS5, and tunnel lifecycle.

mod lifecycle;
mod local_relay;
mod queue;
mod rate_limit;
mod session;
mod socks5;
mod socks5_relay;
mod tunnel;
mod worker;

pub use local_relay::{LocalUdpRelay, RelaySessionStats};
pub use socks5::Socks5UdpAssociation;
pub use socks5_relay::Socks5UdpRelay;
pub use tunnel::TunnelRelay;

#[cfg(test)]
#[path = "socks5_tests.rs"]
mod socks5_tests;
