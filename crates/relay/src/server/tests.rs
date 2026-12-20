//! Loopback integration tests for relay admission, policy, replay, and caps.

use super::*;
use radial_network_path::remote::{build_request, ClientIdentity, RelayLink, MEASURE_NOTE};
use std::net::UdpSocket;

fn test_server(allow_private: bool) -> (RelayServer, [u8; 32], ClientIdentity) {
    let server_id = ServerIdentity::generate().unwrap();
    let client_id = ClientIdentity::generate().unwrap();
    let config = RelayConfig {
        allowed_cidrs: vec!["0.0.0.0/0".into(), "::/0".into()],
        allowed_ports: vec!["1-65535".into()],
        allow_private_destinations: allow_private,
        ..Default::default()
    };
    let mut clients = HashMap::new();
    clients.insert(client_id.public_key(), "owner-pc".into());
    let server = RelayServer::new(config, server_id, None, clients).unwrap();
    (server, client_id.public_key(), client_id)
}

fn wait_for(running: &RunningRelay, predicate: impl Fn(&RelayStats) -> bool) -> RelayStats {
    for _ in 0..200 {
        let stats = running.stats();
        if predicate(&stats) {
            return stats;
        }
        thread::sleep(Duration::from_millis(5));
    }
    running.stats()
}

#[test]
fn authenticated_handshake_probe_and_private_destination_blocking() {
    let (server, client_public, client_id) = test_server(false);
    let server_public = server.public_key();
    let socket = server
        .bind_std(Some("127.0.0.1:0".parse().unwrap()))
        .unwrap();
    let mut running = server.spawn(socket);
    let relay_addr = running.local_addr();
    let _ = MEASURE_NOTE;
    let echo_target = UdpSocket::bind("127.0.0.1:0").unwrap();
    let target_addr = echo_target.local_addr().unwrap();
    let mut client = radial_network_path::remote::RemoteClient::connect(
        client_id.clone(),
        server_public,
        relay_addr,
        Duration::from_secs(2),
    )
    .unwrap();
    assert!(client.probe(Duration::from_secs(2)).unwrap() >= 0.0);
    assert!(client.set_destination(target_addr).is_ok());
    let _ = client.send_data(b"blocked");
    assert!(client.echo(b"blocked", Duration::from_millis(100)).is_err());
    let stats = wait_for(&running, |stats| stats.blocked_destinations >= 1);
    assert!(stats.blocked_destinations >= 1);
    assert_eq!(stats.unauthorized_handshakes, 0);
    assert!(stats.probes >= 1);
    let link = RelayLink {
        host: "127.0.0.1".into(),
        port: relay_addr.port(),
        server_public_key: server_public,
    };
    assert!(RelayLink::parse(&link.to_uri()).is_ok());
    let _ = client_public;
    client.close();
    running.stop().unwrap();
}

#[test]
fn allowed_private_echo_forwards_data_both_ways() {
    let (server, _client_public, client_id) = test_server(true);
    let server_public = server.public_key();
    let socket = server
        .bind_std(Some("127.0.0.1:0".parse().unwrap()))
        .unwrap();
    let mut running = server.spawn(socket);
    let relay_addr = running.local_addr();
    let echo_target = UdpSocket::bind("127.0.0.1:0").unwrap();
    let target_addr = echo_target.local_addr().unwrap();
    let echo_thread = thread::spawn(move || {
        let mut buf = [0u8; 2048];
        let (size, source) = echo_target.recv_from(&mut buf).unwrap();
        echo_target.send_to(&buf[..size], source).unwrap();
    });
    let mut client = radial_network_path::remote::RemoteClient::connect(
        client_id,
        server_public,
        relay_addr,
        Duration::from_secs(2),
    )
    .unwrap();
    client.set_destination(target_addr).unwrap();
    let rtt = client
        .echo(b"through-relay", Duration::from_secs(2))
        .unwrap();
    assert!(rtt >= 0.0);
    let stats = wait_for(&running, |stats| stats.data_returned >= 1);
    assert!(stats.data_forwarded >= 1);
    assert!(stats.data_returned >= 1);
    assert_eq!(stats.blocked_destinations, 0);
    echo_thread.join().unwrap();
    client.close();
    running.stop().unwrap();
}

#[test]
fn unknown_client_gets_no_reply() {
    let (server, _client_public, _client_id) = test_server(true);
    let server_public = server.public_key();
    let socket = server
        .bind_std(Some("127.0.0.1:0".parse().unwrap()))
        .unwrap();
    let mut running = server.spawn(socket);
    let relay_addr = running.local_addr();
    let unknown = ClientIdentity::generate().unwrap();
    let result = radial_network_path::remote::RemoteClient::connect(
        unknown,
        server_public,
        relay_addr,
        Duration::from_millis(250),
    );
    assert!(
        result.is_err(),
        "unknown client must time out without reply"
    );
    assert!(running.stats().unauthorized_handshakes >= 1);
    running.stop().unwrap();
}

#[test]
fn replayed_and_stale_handshakes_are_rejected() {
    let (server, _client_public, client_id) = test_server(true);
    let server_public = server.public_key();
    let socket = server
        .bind_std(Some("127.0.0.1:0".parse().unwrap()))
        .unwrap();
    let mut running = server.spawn(socket);
    let relay_addr = running.local_addr();
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    sender
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let (_state, request) = build_request(&client_id, &server_public, 42, now_ms).unwrap();
    sender.send_to(&request, relay_addr).unwrap();
    let mut buffer = [0u8; 512];
    let (first_len, _) = sender.recv_from(&mut buffer).unwrap();
    assert_eq!(first_len, radial_network_path::remote::RESPONSE_BYTES);
    sender.send_to(&request, relay_addr).unwrap();
    assert!(
        sender.recv_from(&mut buffer).is_err(),
        "replay must be silent"
    );
    let stats = wait_for(&running, |stats| stats.handshake_replays >= 1);
    assert!(stats.handshake_replays >= 1);

    let stale = now_ms.saturating_sub(radial_network_path::remote::MAX_HANDSHAKE_SKEW_MS + 5000);
    let (_state, stale_request) = build_request(&client_id, &server_public, 43, stale).unwrap();
    sender.send_to(&stale_request, relay_addr).unwrap();
    assert!(
        sender.recv_from(&mut buffer).is_err(),
        "stale handshake must be silent"
    );
    let stats = wait_for(&running, |stats| stats.rejected_handshakes >= 1);
    assert!(stats.rejected_handshakes >= 1);
    running.stop().unwrap();
}

#[test]
fn server_handshake_accepts_previous_key_only_when_configured() {
    let current = ServerIdentity::generate().unwrap();
    let previous = ServerIdentity::generate().unwrap();
    let client = ClientIdentity::generate().unwrap();
    let now_ms = 10_000_000;
    let config = RelayConfig {
        allow_private_destinations: true,
        ..Default::default()
    };
    let mut clients = HashMap::new();
    clients.insert(client.public_key(), "owner".into());
    let _server = RelayServer::new(
        config.clone(),
        current.clone(),
        Some(previous.clone()),
        clients.clone(),
    )
    .unwrap();
    let (_state, request) = build_request(&client, &previous.public_key(), 7, now_ms).unwrap();
    let parsed = radial_network_path::remote::parse_request(&request).unwrap();
    assert!(radial_network_path::remote::handshake::accept_request(
        &request, &parsed, &current, now_ms
    )
    .is_err());
    assert!(radial_network_path::remote::handshake::accept_request(
        &request, &parsed, &previous, now_ms
    )
    .is_ok());
    assert!(RelayServer::new(config, current.clone(), Some(current), HashMap::new()).is_err());
}
