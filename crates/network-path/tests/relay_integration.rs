use radial_network_path::config::ResourceLimits;
use radial_network_path::LocalUdpRelay;
use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::Duration;

fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn echo_server(count: usize) -> (SocketAddr, thread::JoinHandle<()>) {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = socket.local_addr().unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let handle = thread::spawn(move || {
        let mut buffer = [0u8; 1500];
        for _ in 0..count {
            if let Ok((length, client)) = socket.recv_from(&mut buffer) {
                socket.send_to(&buffer[..length], client).unwrap();
            }
        }
    });
    (address, handle)
}

#[test]
fn direct_relays_multiple_clients_to_the_correct_session() {
    let (destination, echo) = echo_server(2);
    let bind: SocketAddr = format!("127.0.0.1:{}", free_port()).parse().unwrap();
    let mut relay =
        LocalUdpRelay::start_direct(bind, destination, ResourceLimits::default()).unwrap();
    let first = UdpSocket::bind("127.0.0.1:0").unwrap();
    let second = UdpSocket::bind("127.0.0.1:0").unwrap();
    for socket in [&first, &second] {
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
    }
    first.send_to(b"first", relay.local_addr()).unwrap();
    second.send_to(b"second", relay.local_addr()).unwrap();
    let mut buffer = [0u8; 32];
    let (first_len, first_source) = first.recv_from(&mut buffer).unwrap();
    assert_eq!(&buffer[..first_len], b"first");
    assert_eq!(first_source, relay.local_addr());
    let (second_len, _) = second.recv_from(&mut buffer).unwrap();
    assert_eq!(&buffer[..second_len], b"second");
    thread::sleep(Duration::from_millis(20));
    assert_eq!(relay.stats().active_sessions, 2);
    relay.stop().unwrap();
    assert_eq!(relay.stats().active_sessions, 0);
    echo.join().unwrap();
}

#[test]
fn per_client_rate_limit_drops_instead_of_buffering_a_flood() {
    let (destination, echo) = echo_server(1);
    let bind: SocketAddr = format!("127.0.0.1:{}", free_port()).parse().unwrap();
    let limits = ResourceLimits {
        client_packets_per_second: 1,
        ..Default::default()
    };
    let mut relay = LocalUdpRelay::start_direct(bind, destination, limits).unwrap();
    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    client.send_to(b"accepted", relay.local_addr()).unwrap();
    client.send_to(b"limited", relay.local_addr()).unwrap();
    let mut buffer = [0u8; 32];
    let (length, _) = client.recv_from(&mut buffer).unwrap();
    assert_eq!(&buffer[..length], b"accepted");
    thread::sleep(Duration::from_millis(20));
    assert!(relay.stats().rate_limited >= 1);
    relay.stop().unwrap();
    echo.join().unwrap();
}
