//! User-mode UDP steering engine for Lower the Ping!.
//!
//! The engine is transport-agnostic and device-agnostic: a [`tun::TunDevice`]
//! supplies IPv4 packets and a [`transport::RelayTransport`] carries UDP
//! payloads through the authenticated relay. The real Wintun adapter and
//! `lower-ping-helper` live behind `cfg(windows)`; the in-memory device and
//! loopback transport make the full path testable without admin rights.
//!
//! Scope: IPv4 UDP only. IPv6 and TCP are intentionally out of scope and are
//! left on the normal direct path. Any relay/device error fails open: the
//! engine becomes inactive and the caller removes its owned host routes.

pub mod engine;
#[cfg(windows)]
pub mod helper_support;
pub mod ipv4;
pub mod nat;
pub mod transport;
pub mod tun;
#[cfg(windows)]
pub mod wintun;
#[cfg(windows)]
mod wintun_verify;

pub use engine::{PumpReport, SteeringConfig, SteeringEngine};
pub use ipv4::{build_udp_v4, parse_udp_v4, UdpDatagram};
pub use nat::{NatEntry, NatTable};
pub use transport::{ClientTransport, RelayTransport};
pub use tun::{MemoryTun, TunDevice};
