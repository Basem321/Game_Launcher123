//! Stateful steering engine: TUN packets -> NAT -> relay -> TUN packets.

use crate::ipv4::{build_udp_v4, parse_udp_v4};
use crate::nat::NatTable;
use crate::transport::RelayTransport;
use crate::tun::TunDevice;
use std::net::{SocketAddr, SocketAddrV4};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct SteeringConfig {
    pub probe_interval_ms: u64,
    pub max_flows: usize,
    pub flow_ttl_ms: u64,
    pub max_packets_per_pump: usize,
}

impl Default for SteeringConfig {
    fn default() -> Self {
        Self {
            probe_interval_ms: 1000,
            max_flows: 512,
            flow_ttl_ms: 120_000,
            max_packets_per_pump: 64,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PumpReport {
    pub active: bool,
    pub packets_in: usize,
    pub packets_forwarded: usize,
    pub packets_returned: usize,
    pub dropped_unsupported: usize,
    /// Set once when a relay/device failure switched the engine to fail-open.
    pub fail_open: Option<String>,
}

pub struct SteeringEngine<T: TunDevice, R: RelayTransport> {
    tun: T,
    transport: R,
    nat: NatTable,
    config: SteeringConfig,
    active: bool,
    last_probe_ms: u64,
}

impl<T: TunDevice, R: RelayTransport> SteeringEngine<T, R> {
    pub fn new(tun: T, transport: R, config: SteeringConfig) -> Self {
        let nat = NatTable::new(config.max_flows, config.flow_ttl_ms);
        Self {
            tun,
            transport,
            nat,
            config,
            active: false,
            last_probe_ms: 0,
        }
    }

    pub fn start(&mut self) {
        self.active = true;
        self.last_probe_ms = 0;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn tun(&self) -> &T {
        &self.tun
    }

    pub fn tun_mut(&mut self) -> &mut T {
        &mut self.tun
    }

    pub fn nat_len(&self) -> usize {
        self.nat.len()
    }

    fn fail_open(&mut self, reason: String, report: &mut PumpReport) {
        self.active = false;
        self.nat.clear();
        report.active = false;
        report.fail_open = Some(reason);
    }

    /// Processes one bounded batch of outbound and inbound packets and runs
    /// the liveness probe when due. Never blocks longer than one pump.
    pub fn pump(&mut self, now_ms: u64) -> PumpReport {
        let mut report = PumpReport {
            active: self.active,
            ..Default::default()
        };
        if !self.active {
            return report;
        }
        for _ in 0..self.config.max_packets_per_pump {
            let packet = match self.tun.read_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => break,
                Err(error) => {
                    self.fail_open(format!("tun read failed: {error}"), &mut report);
                    return report;
                }
            };
            report.packets_in += 1;
            let Some(datagram) = parse_udp_v4(&packet) else {
                // IPv6/TCP/other traffic is out of scope and left alone.
                report.dropped_unsupported += 1;
                continue;
            };
            let client = SocketAddrV4::new(datagram.src, datagram.src_port);
            let remote = SocketAddrV4::new(datagram.dst, datagram.dst_port);
            self.nat.observe_outbound(client, remote, now_ms);
            if let Err(error) = self
                .transport
                .send(SocketAddr::V4(remote), &datagram.payload)
            {
                self.fail_open(error, &mut report);
                return report;
            }
            report.packets_forwarded += 1;
        }
        for _ in 0..self.config.max_packets_per_pump {
            let received = match self.transport.recv(Duration::from_millis(1)) {
                Ok(Some(item)) => item,
                Ok(None) => break,
                Err(error) => {
                    self.fail_open(error, &mut report);
                    return report;
                }
            };
            let (SocketAddr::V4(remote), payload) = received else {
                continue;
            };
            let Some(flow) = self.nat.translate_inbound(remote, now_ms) else {
                continue;
            };
            let Some(packet) = build_udp_v4(
                *remote.ip(),
                remote.port(),
                *flow.client.ip(),
                flow.client.port(),
                &payload,
            ) else {
                continue;
            };
            if let Err(error) = self.tun.write_packet(&packet) {
                self.fail_open(format!("tun write failed: {error}"), &mut report);
                return report;
            }
            report.packets_returned += 1;
        }
        if now_ms.saturating_sub(self.last_probe_ms) >= self.config.probe_interval_ms {
            self.last_probe_ms = now_ms;
            if let Err(error) = self.transport.probe() {
                self.fail_open(error, &mut report);
                return report;
            }
        }
        report.active = self.active;
        report
    }
}
