use super::*;
use crate::protocol::Destination;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::thread;
use std::time::Duration;

fn mock_server(
    authenticated: bool,
    expected_request: Vec<u8>,
    reply_mode: u8,
) -> (SocketAddr, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let relay = UdpSocket::bind("127.0.0.1:0").unwrap();
    let relay_address = relay.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut control, _) = listener.accept().unwrap();
        let mut greeting = [0u8; 2];
        control.read_exact(&mut greeting).unwrap();
        assert_eq!(greeting[0], 5);
        let mut methods = vec![0u8; greeting[1] as usize];
        control.read_exact(&mut methods).unwrap();
        if authenticated {
            assert!(methods.contains(&2));
            control.write_all(&[5, 2]).unwrap();
            let mut header = [0u8; 2];
            control.read_exact(&mut header).unwrap();
            let ulen = header[1] as usize;
            let mut username = vec![0u8; ulen];
            control.read_exact(&mut username).unwrap();
            let mut plen = [0u8; 1];
            control.read_exact(&mut plen).unwrap();
            let mut password = vec![0u8; plen[0] as usize];
            control.read_exact(&mut password).unwrap();
            assert_eq!(username, b"user");
            assert_eq!(password, b"pass");
            control.write_all(&[1, 0]).unwrap();
        } else {
            control.write_all(&[5, 0]).unwrap();
        }
        let mut request = [0u8; 10];
        control.read_exact(&mut request).unwrap();
        assert_eq!(request[1], 3);
        control
            .write_all(&[5, 0, 0, 1, 127, 0, 0, 1])
            .and_then(|_| control.write_all(&relay_address.port().to_be_bytes()))
            .unwrap();
        relay
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut buffer = [0u8; 2048];
        let (length, client) = relay.recv_from(&mut buffer).unwrap();
        assert_eq!(&buffer[..length], &expected_request[..]);
        if reply_mode == 0 {
            relay.send_to(&buffer[..length], client).unwrap();
        } else if reply_mode == 1 {
            let mut fragmented = buffer[..length].to_vec();
            fragmented[2] = 1;
            relay.send_to(&fragmented, client).unwrap();
        } else {
            let mut malformed = buffer[..length].to_vec();
            malformed[3] = 1;
            malformed[4] = 9;
            relay.send_to(&malformed[..8], client).unwrap();
        }
    });
    (address, handle)
}

fn run_round_trip(authenticated: bool, destination: Destination, payload: &[u8]) {
    let mut expected = vec![0, 0, 0];
    expected.extend(destination.encode_socks5().unwrap());
    expected.extend_from_slice(payload);
    let (proxy, server) = mock_server(authenticated, expected, 0);
    let auth = authenticated.then_some(("user", "pass"));
    let association = Socks5UdpAssociation::connect(proxy, auth, Duration::from_secs(2)).unwrap();
    association.send_to(&destination, payload).unwrap();
    let (returned, body) = association.recv_from().unwrap();
    assert_eq!(returned, destination);
    assert_eq!(body, payload);
    association.close();
    server.join().unwrap();
}

#[test]
fn rfc1928_wire_format_round_trips_ipv4_ipv6_and_domain() {
    run_round_trip(
        true,
        Destination::Domain("game.invalid".into(), 27015),
        b"ping",
    );
    run_round_trip(false, Destination::V4([127, 0, 0, 1], 1234), b"x");
    run_round_trip(
        true,
        Destination::V6([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 9000),
        b"v6",
    );
}

#[test]
fn socks5_destination_codec_matches_rfc_and_rejects_malformed() {
    assert_eq!(
        Destination::V4([127, 0, 0, 1], 1234)
            .encode_socks5()
            .unwrap(),
        vec![1, 127, 0, 0, 1, 0x04, 0xd2]
    );
    let mut v6 = vec![4];
    v6.extend([0u8; 15]);
    v6.push(1);
    v6.extend(9000u16.to_be_bytes());
    assert_eq!(
        Destination::V6([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 9000)
            .encode_socks5()
            .unwrap(),
        v6
    );
    let domain = Destination::Domain("a.b".into(), 53)
        .encode_socks5()
        .unwrap();
    assert_eq!(&domain[..5], &[3, 3, b'a', b'.', b'b']);
    let (parsed, used) = Destination::decode_socks5_prefix(&domain).unwrap();
    assert_eq!(used, domain.len());
    assert_eq!(parsed, Destination::Domain("a.b".into(), 53));
    assert!(Destination::decode_socks5_prefix(&[1, 127, 0, 0]).is_err());
    assert!(Destination::decode_socks5_prefix(&[4, 0, 0]).is_err());
    assert!(Destination::decode_socks5_prefix(&[3, 0, 0, 0]).is_err());
    assert!(Destination::decode_socks5_prefix(&[3, 2, b'a', 0, 0]).is_err());
    assert!(Destination::decode_socks5_prefix(&[9, 0, 0]).is_err());
    assert!(Destination::decode(&[1, 4, 127, 0, 0]).is_err());
}

#[test]
fn fragmented_and_malformed_socks_replies_are_rejected() {
    for mode in [1u8, 2u8] {
        let destination = Destination::V4([127, 0, 0, 1], 1234);
        let mut expected = vec![0, 0, 0];
        expected.extend(destination.encode_socks5().unwrap());
        expected.extend_from_slice(b"x");
        let (proxy, server) = mock_server(false, expected, mode);
        let association =
            Socks5UdpAssociation::connect(proxy, None, Duration::from_secs(2)).unwrap();
        association.send_to(&destination, b"x").unwrap();
        assert!(association.recv_from().is_err());
        association.close();
        server.join().unwrap();
    }
}

#[test]
fn negotiation_failure_and_auth_rejection_are_structured() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut control, _) = listener.accept().unwrap();
        let mut greeting = [0u8; 2];
        control.read_exact(&mut greeting).unwrap();
        let mut methods = vec![0u8; greeting[1] as usize];
        control.read_exact(&mut methods).unwrap();
        control.write_all(&[5, 0xff]).unwrap();
    });
    let error = Socks5UdpAssociation::connect(proxy, None, Duration::from_secs(2)).unwrap_err();
    assert_eq!(error.code, "Socks5Rejected");
    server.join().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut control, _) = listener.accept().unwrap();
        let mut greeting = [0u8; 2];
        control.read_exact(&mut greeting).unwrap();
        let mut methods = vec![0u8; greeting[1] as usize];
        control.read_exact(&mut methods).unwrap();
        control.write_all(&[5, 2]).unwrap();
        let mut header = [0u8; 2];
        control.read_exact(&mut header).unwrap();
        let mut rest = vec![0u8; header[1] as usize + 1 + 5];
        control.read_exact(&mut rest).unwrap();
        control.write_all(&[1, 1]).unwrap();
    });
    let error =
        Socks5UdpAssociation::connect(proxy, Some(("user", "wrong")), Duration::from_secs(2))
            .unwrap_err();
    assert_eq!(error.code, "Socks5AuthenticationFailed");
    server.join().unwrap();
}

#[test]
fn invalid_arguments_fail_before_connecting() {
    let dummy = "127.0.0.1:1".parse().unwrap();
    assert!(Socks5UdpAssociation::connect(dummy, None, Duration::ZERO).is_err());
    assert!(Socks5UdpAssociation::connect(dummy, None, Duration::from_secs(11)).is_err());
    assert!(Destination::Domain("x".into(), 0).encode_socks5().is_err());
    assert!(Destination::Domain("bad\0".into(), 1)
        .encode_socks5()
        .is_err());
}
