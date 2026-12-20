//! Loopback end-to-end tests: fake TUN + real radial-relay + UDP echo.

use radial_network_path::remote::{ClientIdentity, ServerIdentity};
use radial_relay::{RelayConfig, RelayServer};
use radial_steering::engine::{SteeringConfig, SteeringEngine};
use radial_steering::ipv4::{build_udp_v4, parse_udp_v4};
use radial_steering::transport::{ClientTransport, RelayTransport};
use radial_steering::tun::MemoryTun;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

struct Harness {
    relay: radial_relay::RunningRelay,
    echo_addr: SocketAddr,
    stop_echo: Arc<AtomicBool>,
    echo_join: Option<thread::JoinHandle<()>>,
    identity: ClientIdentity,
    server_public: [u8; 32],
}

impl Harness {
    fn start() -> Self {
        let server_id = ServerIdentity::generate().unwrap();
        let client_id = ClientIdentity::generate().unwrap();
        let mut clients = HashMap::new();
        clients.insert(client_id.public_key(), "test-client".into());
        let config = RelayConfig {
            allowed_cidrs: vec!["0.0.0.0/0".into()],
            allowed_ports: vec!["1-65535".into()],
            allow_private_destinations: true,
            ..Default::default()
        };
        let server = RelayServer::new(config, server_id, None, clients).unwrap();
        let server_public = server.public_key();
        let socket = server
            .bind_std(Some("127.0.0.1:0".parse().unwrap()))
            .unwrap();
        let relay = server.spawn(socket);
        let echo = UdpSocket::bind("127.0.0.1:0").unwrap();
        echo.set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let echo_addr = echo.local_addr().unwrap();
        let stop_echo = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop_echo);
        let echo_join = thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !stop_flag.load(Ordering::Relaxed) {
                if let Ok((size, source)) = echo.recv_from(&mut buf) {
                    let _ = echo.send_to(&buf[..size], source);
                }
            }
        });
        Self {
            relay,
            echo_addr,
            stop_echo,
            echo_join: Some(echo_join),
            identity: client_id,
            server_public,
        }
    }

    fn transport(&self) -> ClientTransport {
        ClientTransport::new(
            self.identity.clone(),
            self.server_public,
            self.relay.local_addr(),
            Duration::from_secs(2),
        )
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.stop_echo.store(true, Ordering::Relaxed);
        if let Some(join) = self.echo_join.take() {
            let _ = join.join();
        }
        let _ = self.relay.stop();
    }
}

fn game_packet(target: SocketAddr, payload: &[u8]) -> Vec<u8> {
    let SocketAddr::V4(target) = target else {
        panic!("test target must be IPv4");
    };
    build_udp_v4(
        Ipv4Addr::new(10, 66, 0, 2),
        50000,
        *target.ip(),
        target.port(),
        payload,
    )
    .unwrap()
}

fn pump_until<R: RelayTransport>(
    engine: &mut SteeringEngine<MemoryTun, R>,
    written_before: usize,
    expect: usize,
    now_ms: &mut u64,
) -> Vec<Vec<u8>> {
    for _ in 0..400 {
        *now_ms += 10;
        let _ = engine.pump(*now_ms);
        if engine.tun().written().len() >= written_before + expect {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    engine.tun().written()[written_before..].to_vec()
}

#[test]
fn loopback_round_trip_preserves_payload_and_nat_mapping() {
    let harness = Harness::start();
    let mut tun = MemoryTun::new("radial-test");
    tun.inject_from_os(game_packet(harness.echo_addr, b"ping-through-relay"));
    let mut engine = SteeringEngine::new(tun, harness.transport(), SteeringConfig::default());
    engine.start();
    let mut now = 1000;
    let out = pump_until(&mut engine, 0, 1, &mut now);
    assert_eq!(out.len(), 1, "expected one returned packet");
    let parsed = parse_udp_v4(&out[0]).unwrap();
    assert_eq!(parsed.payload, b"ping-through-relay");
    assert_eq!(parsed.src, Ipv4Addr::LOCALHOST);
    assert_eq!(parsed.dst, Ipv4Addr::new(10, 66, 0, 2));
    assert_eq!(parsed.src_port, harness.echo_addr.port());
    assert_eq!(parsed.dst_port, 50000);
    assert!(engine.is_active());
    assert!(engine.nat_len() >= 1);
}

struct FaultTransport {
    inner: ClientTransport,
    sends: usize,
    stashed: Option<(SocketAddr, Vec<u8>)>,
}

impl FaultTransport {
    fn new(inner: ClientTransport) -> Self {
        Self {
            inner,
            sends: 0,
            stashed: None,
        }
    }
}

impl RelayTransport for FaultTransport {
    fn send(&mut self, dest: SocketAddr, payload: &[u8]) -> Result<(), String> {
        self.sends += 1;
        match self.sends {
            1 => {
                // Hold the first packet for reordering.
                self.stashed = Some((dest, payload.to_vec()));
                Ok(())
            }
            2 => Ok(()), // Drop the second packet.
            3 => {
                // Duplicate the third packet.
                self.inner.send(dest, payload)?;
                self.inner.send(dest, payload)
            }
            4 => {
                // Send the fourth packet before the stashed first packet.
                self.inner.send(dest, payload)?;
                if let Some((stash_dest, stash_payload)) = self.stashed.take() {
                    self.inner.send(stash_dest, &stash_payload)?;
                }
                Ok(())
            }
            _ => self.inner.send(dest, payload),
        }
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<(SocketAddr, Vec<u8>)>, String> {
        self.inner.recv(timeout)
    }

    fn probe(&mut self) -> Result<f64, String> {
        self.inner.probe()
    }
}

#[test]
fn loss_reordering_and_duplication_are_handled_without_corruption() {
    let harness = Harness::start();
    let mut tun = MemoryTun::new("radial-test");
    for index in 1..=4u8 {
        tun.inject_from_os(game_packet(
            harness.echo_addr,
            format!("flow-{index}").as_bytes(),
        ));
    }
    let mut engine = SteeringEngine::new(
        tun,
        FaultTransport::new(harness.transport()),
        SteeringConfig::default(),
    );
    engine.start();
    let mut now = 1000;
    let out = pump_until(&mut engine, 0, 4, &mut now);
    let mut payloads: Vec<String> = out
        .iter()
        .filter_map(|packet| parse_udp_v4(packet))
        .map(|datagram| String::from_utf8(datagram.payload).unwrap())
        .collect();
    payloads.sort();
    // Packet 2 was lost; packet 3 was duplicated; packets 4 then 1 arrived
    // reordered. Every delivered response maps back to the right client port.
    assert_eq!(
        payloads,
        vec![
            "flow-1".to_string(),
            "flow-3".to_string(),
            "flow-3".to_string(),
            "flow-4".to_string()
        ]
    );
    for packet in &out {
        let parsed = parse_udp_v4(packet).unwrap();
        assert_eq!(parsed.dst, Ipv4Addr::new(10, 66, 0, 2));
        assert_eq!(parsed.dst_port, 50000);
    }
    assert!(engine.is_active());
}

#[test]
fn relay_death_fails_open_and_clears_state() {
    let mut harness = Harness::start();
    let mut tun = MemoryTun::new("radial-test");
    tun.inject_from_os(game_packet(harness.echo_addr, b"before-death"));
    let mut engine = SteeringEngine::new(tun, harness.transport(), SteeringConfig::default());
    engine.start();
    let mut now = 1000;
    let out = pump_until(&mut engine, 0, 1, &mut now);
    assert_eq!(out.len(), 1);
    harness.relay.stop().unwrap();
    // Advance past the probe interval; the failed probe must fail open.
    let report = engine.pump(now + 5000);
    assert!(report.fail_open.is_some(), "{report:?}");
    assert!(!engine.is_active());
    assert_eq!(engine.nat_len(), 0);
    // Once inactive the engine forwards nothing and never blackholes new
    // traffic into the relay (the helper restores routes to direct).
    engine
        .tun_mut()
        .inject_from_os(game_packet(harness.echo_addr, b"after"));
    let written_before = engine.tun().written().len();
    let later = engine.pump(now + 6000);
    assert!(!later.active);
    assert_eq!(later.packets_forwarded, 0);
    assert_eq!(engine.tun().written().len(), written_before);
    let _ = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1);
}

#[test]
fn non_udp_and_ipv6_packets_are_left_out_of_scope() {
    let harness = Harness::start();
    let mut tun = MemoryTun::new("radial-test");
    let mut tcp = game_packet(harness.echo_addr, b"tcp");
    tcp[9] = 6;
    tun.inject_from_os(tcp);
    let mut v6 = vec![0u8; 48];
    v6[0] = 0x60;
    tun.inject_from_os(v6);
    let mut engine = SteeringEngine::new(tun, harness.transport(), SteeringConfig::default());
    engine.start();
    let report = engine.pump(1000);
    assert_eq!(report.packets_in, 2);
    assert_eq!(report.dropped_unsupported, 2);
    assert_eq!(report.packets_forwarded, 0);
    assert!(engine.is_active());
}
