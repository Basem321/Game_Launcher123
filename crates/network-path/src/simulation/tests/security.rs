use super::*;
use crate::config::SchedulingPolicy;
use crate::protocol::{Destination, Direction, MessageType};
use crate::simulation::SimDirection;

#[test]
fn unauthenticated_malformed_and_wrong_session_packets_never_allocate_state() {
    let mut tunnel = tunnel(
        21,
        vec![(1, link(10, 0, 0))],
        SchedulingPolicy::SingleBest,
        1,
    );
    let destination = Destination::from_socket("127.0.0.1:27015".parse().unwrap());
    let setup_payload = destination.encode().unwrap();
    let wrong_key = seal_raw(
        [0x99; 32],
        SESSION,
        1,
        1,
        1_000,
        MessageType::SessionSetup,
        &setup_payload,
    );
    let wrong_session = seal_raw(
        KEY_C2P,
        SESSION + 1,
        1,
        1,
        1_000,
        MessageType::SessionSetup,
        &setup_payload,
    );
    let malformed = vec![
        Vec::new(),
        b"RNP1".to_vec(),
        vec![0u8; 64],
        wrong_key,
        wrong_session,
    ];
    for bytes in malformed {
        tunnel
            .inject_raw(SimDirection::Uplink, 1, bytes, 1_000)
            .unwrap();
    }
    let events = tunnel.pump(1_000).unwrap();
    assert!(events.is_empty());
    assert_eq!(
        tunnel.peer.replay.len(),
        0,
        "no state before authentication"
    );
    let stats = tunnel.stats();
    assert_eq!(stats.setup_accepted, 0);
    assert!(stats.auth_failures >= 1);
    assert!(stats.invalid_packets >= 1);

    let events = establish(&mut tunnel, 10).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::SessionEstablished { .. }
    )));
    assert_eq!(tunnel.stats().setup_accepted, 1);

    let tampered = {
        let mut wire = seal_raw(KEY_C2P, SESSION, 9, 1, 1_050, MessageType::Data, b"nope");
        let last = wire.len() - 1;
        wire[last] ^= 0x55;
        wire
    };
    let wrong_path = seal_raw(KEY_C2P, SESSION, 10, 2, 1_050, MessageType::Data, b"nope");
    tunnel
        .inject_raw(SimDirection::Uplink, 1, tampered, 1_060)
        .unwrap();
    tunnel
        .inject_raw(SimDirection::Uplink, 1, wrong_path, 1_060)
        .unwrap();
    let before = tunnel.stats();
    let events = tunnel.pump(1_060).unwrap();
    assert!(events.is_empty());
    assert!(tunnel.forwarded().is_empty());
    let after = tunnel.stats();
    assert_eq!(after.auth_failures, before.auth_failures + 1);
    assert!(after.invalid_packets > before.invalid_packets);

    let legitimate = seal_raw(KEY_C2P, SESSION, 11, 1, 1_070, MessageType::Data, b"ok");
    for length in [0usize, 4, 20, 39] {
        tunnel
            .inject_raw(
                SimDirection::Uplink,
                1,
                legitimate[..length].to_vec(),
                1_070,
            )
            .unwrap();
    }
    tunnel
        .inject_raw(SimDirection::Uplink, 1, legitimate, 1_070)
        .unwrap();
    let events = tunnel.pump(1_070).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::Forwarded { bytes: 2, .. }
    )));
    assert_eq!(tunnel.forwarded(), &[b"ok".to_vec()]);
    assert!(tunnel.stats().invalid_packets > after.invalid_packets);
}

#[test]
fn replay_window_rejects_duplicates_and_stale_reordering_is_bounded() {
    let mut tunnel = tunnel(
        23,
        vec![(1, link(10, 0, 0))],
        SchedulingPolicy::SingleBest,
        1,
    );
    establish(&mut tunnel, 10).unwrap();
    for (sequence, payload) in [(20u64, b"twenty".as_slice()), (19, b"nineteen")] {
        let wire = seal_raw(
            KEY_C2P,
            SESSION,
            sequence,
            1,
            2_000,
            MessageType::Data,
            payload,
        );
        tunnel
            .inject_raw(SimDirection::Uplink, 1, wire, 2_000)
            .unwrap();
    }
    let events = tunnel.pump(2_000).unwrap();
    assert_eq!(
        tunnel.forwarded(),
        &[b"twenty".to_vec(), b"nineteen".to_vec()]
    );
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::Forwarded { .. }
    )));

    let duplicate_20 = seal_raw(KEY_C2P, SESSION, 20, 1, 2_000, MessageType::Data, b"dup");
    tunnel
        .inject_raw(SimDirection::Uplink, 1, duplicate_20, 2_000)
        .unwrap();
    let events = tunnel.pump(2_000).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::DuplicateDropped { sequence: 20, .. }
    )));

    let newest = seal_raw(
        KEY_C2P,
        SESSION,
        5_000,
        1,
        2_000,
        MessageType::Data,
        b"newest",
    );
    let stale = seal_raw(KEY_C2P, SESSION, 1, 1, 2_000, MessageType::Data, b"stale");
    tunnel
        .inject_raw(SimDirection::Uplink, 1, newest, 2_000)
        .unwrap();
    tunnel
        .inject_raw(SimDirection::Uplink, 1, stale, 2_000)
        .unwrap();
    let events = tunnel.pump(2_000).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::DuplicateDropped { sequence: 1, .. }
    )));
    assert_eq!(tunnel.forwarded().len(), 3);
    assert_eq!(tunnel.stats().duplicates_dropped, 2);
}

#[test]
fn key_rotation_accepts_one_previous_key_and_rejects_older_keys() {
    let mut fresh = tunnel(
        1,
        vec![(1, link(10, 0, 0))],
        SchedulingPolicy::SingleBest,
        1,
    );
    expect_error(fresh.rotate_keys([3; 32], [4; 32]), "SessionNotEstablished");

    let mut tunnel = tunnel(
        29,
        vec![(1, link(100, 0, 0))],
        SchedulingPolicy::SingleBest,
        1,
    );
    establish(&mut tunnel, 100).unwrap();
    for round in 0..3u64 {
        let _ = probe_events(&mut tunnel, 1, 1_300 + round * 1_000, 100).unwrap();
    }
    assert_eq!(tunnel.healthy_paths(3_600), 1);

    let first = tunnel.send_data(b"old-key", 3_600).unwrap();
    assert_eq!(first.sequence, 5);
    tunnel.rotate_keys([0x33; 32], [0x44; 32]).unwrap();
    let events = tunnel.pump(3_700).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::Forwarded { bytes: 7, .. }
    )));
    assert_eq!(
        tunnel.stats().auth_failures,
        0,
        "in-flight old key accepted as previous"
    );

    let second = tunnel.send_data(b"new-key", 3_710).unwrap();
    assert_eq!(second.sequence, 6);
    assert!(has_event(&tunnel.pump(3_810).unwrap(), |event| matches!(
        event,
        SimEvent::Forwarded { bytes: 7, .. }
    )));

    tunnel.rotate_keys([0x55; 32], [0x66; 32]).unwrap();
    let third = tunnel.send_data(b"current", 3_830).unwrap();
    assert_eq!(third.sequence, 7);
    assert!(has_event(&tunnel.pump(3_930).unwrap(), |event| matches!(
        event,
        SimEvent::Forwarded { bytes: 7, .. }
    )));

    let original_only = seal_raw(
        KEY_C2P,
        SESSION,
        100,
        1,
        3_950,
        MessageType::Data,
        b"rejected",
    );
    tunnel
        .inject_raw(SimDirection::Uplink, 1, original_only, 3_950)
        .unwrap();
    let events = tunnel.pump(3_950).unwrap();
    assert!(events.is_empty());
    assert_eq!(
        tunnel.stats().auth_failures,
        1,
        "two rotations old key is gone"
    );

    let previous_packet = {
        let keys = Keyring::with_previous([0x33; 32], [0; 32]);
        Packet::new(
            MessageType::Data,
            SESSION,
            99,
            1,
            3_960,
            b"previous".to_vec(),
        )
        .seal(&keys, Direction::ClientToPeer, 1_200)
        .unwrap()
    };
    tunnel
        .inject_raw(SimDirection::Uplink, 1, previous_packet, 3_960)
        .unwrap();
    let events = tunnel.pump(3_960).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::Forwarded { bytes: 8, .. }
    )));
    assert_eq!(tunnel.forwarded().len(), 4);
    assert_eq!(tunnel.stats().auth_failures, 1);
}
