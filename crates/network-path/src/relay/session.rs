//! One direct-relay client and its isolated upstream socket.

use super::queue::PacketQueue;
use super::rate_limit::TokenBucket;
use crate::error::{EngineError, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

pub struct ClientSession {
    pub upstream: UdpSocket,
    pub queue: PacketQueue,
    pub limiter: TokenBucket,
    pub last_activity_ms: u64,
}

impl ClientSession {
    pub fn new(destination: SocketAddr, now_ms: u64, packets_per_second: u32) -> Result<Self> {
        let unspecified = match destination {
            SocketAddr::V4(_) => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            SocketAddr::V6(_) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        };
        let upstream = UdpSocket::bind(SocketAddr::new(unspecified, 0))
            .map_err(|error| EngineError::io("bind upstream UDP socket", &error))?;
        upstream
            .set_nonblocking(true)
            .map_err(|error| EngineError::io("configure upstream UDP socket", &error))?;
        Ok(Self {
            upstream,
            queue: PacketQueue::new(),
            limiter: TokenBucket::new(packets_per_second, now_ms),
            last_activity_ms: now_ms,
        })
    }
}
