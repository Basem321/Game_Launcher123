use crate::error::EngineError;
use crate::protocol::*;

const NOW: u64 = 1_800_000_000_000;
fn packet(sequence: u64) -> Packet {
    Packet::new(
        MessageType::Data,
        42,
        sequence,
        1,
        NOW,
        b"neutral payload".to_vec(),
    )
}

#[test]
fn authenticated_round_trip_and_metadata_tamper_rejection() {
    let keys = Keyring::new([7; 32]);
    let encoded = packet(1)
        .seal(&keys, Direction::ClientToPeer, 1200)
        .unwrap();
    let opened = Packet::open(&encoded, &keys, Direction::ClientToPeer, NOW, 1200).unwrap();
    assert_eq!(opened.payload, packet(1).payload);
    assert_eq!(opened.header.session_id, 42);
    assert_eq!(opened.header.sequence, 1);
    assert_eq!(opened.header.key_id, 1);
    for index in [0, 4, 5, 6, 24, 28, encoded.len() - 1] {
        let mut changed = encoded.clone();
        changed[index] ^= 1;
        assert!(
            Packet::open(&changed, &keys, Direction::ClientToPeer, NOW, 1200).is_err(),
            "tamper at {index}"
        );
    }
}

#[test]
fn wrong_direction_key_and_all_truncations_fail_closed() {
    let keys = Keyring::new([9; 32]);
    let encoded = packet(2)
        .seal(&keys, Direction::ClientToPeer, 1200)
        .unwrap();
    assert!(Packet::open(&encoded, &keys, Direction::PeerToClient, NOW, 1200).is_err());
    assert!(Packet::open(
        &encoded,
        &Keyring::new([8; 32]),
        Direction::ClientToPeer,
        NOW,
        1200
    )
    .is_err());
    for len in 0..encoded.len() {
        assert!(Packet::open(&encoded[..len], &keys, Direction::ClientToPeer, NOW, 1200).is_err());
    }
}

#[test]
fn previous_key_rotation_is_bounded_and_current_key_seals() {
    let old = Keyring::new([1; 32]);
    let previous_encoded = packet(3).seal(&old, Direction::ClientToPeer, 1200).unwrap();
    let rotated = Keyring::with_previous([2; 32], [1; 32]);
    Packet::open(
        &previous_encoded,
        &rotated,
        Direction::ClientToPeer,
        NOW,
        1200,
    )
    .unwrap();
    let current = packet(4)
        .seal(&rotated, Direction::ClientToPeer, 1200)
        .unwrap();
    assert_eq!(current[26..28], 2u16.to_be_bytes());
    assert!(Packet::open(&current, &old, Direction::ClientToPeer, NOW, 1200).is_err());
}

#[test]
fn destination_codecs_cover_ip_and_domain_and_reject_bad_lengths() {
    for destination in [
        Destination::V4([127, 0, 0, 1], 9000),
        Destination::V6([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 9001),
        Destination::Domain("example.invalid".into(), 443),
    ] {
        let encoded = destination.encode().unwrap();
        assert_eq!(Destination::decode(&encoded).unwrap().0, destination);
    }
    assert!(Destination::decode(&[3, 2, b'a']).is_err());
    assert!(Destination::Domain("x".into(), 0).encode().is_err());
}

#[test]
fn random_session_ids_are_nonzero_and_distinct() {
    let a = random_session_id().unwrap();
    let b = random_session_id().unwrap();
    assert_ne!(a, 0);
    assert_ne!(a, b);
}

#[test]
fn stale_packets_are_rejected_after_authentication() {
    let keys = Keyring::new([4; 32]);
    let encoded = packet(8)
        .seal(&keys, Direction::ClientToPeer, 1200)
        .unwrap();
    let error: EngineError = Packet::open(
        &encoded,
        &keys,
        Direction::ClientToPeer,
        NOW + 130_000,
        1200,
    )
    .unwrap_err();
    assert_eq!(error.code, "InvalidTimestamp");
}
