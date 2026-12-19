use super::*;
use crate::simulation::SimDirection;

#[test]
fn peer_idle_expiry_and_reply_source_path_validation() {
    let mut tunnel = tunnel(
        31,
        vec![(1, link(10, 0, 0))],
        SchedulingPolicy::SingleBest,
        1,
    );
    establish(&mut tunnel, 10).unwrap();
    let wrong_path_reply = Packet::new(MessageType::Heartbeat, SESSION, 1, 2, 1_100, Vec::new())
        .seal(&Keyring::new(KEY_P2C), Direction::PeerToClient, 1_200)
        .unwrap();
    tunnel
        .inject_raw(SimDirection::Downlink, 1, wrong_path_reply, 1_100)
        .unwrap();
    let events = tunnel.pump(1_100).unwrap();
    assert!(events.is_empty());
    assert!(tunnel.stats().invalid_packets >= 1);

    assert!(tunnel.expire(120_000).is_none());
    let expired = tunnel.expire(130_000).expect("idle session expires");
    assert!(matches!(expired, SimEvent::Expired { .. }));
    assert_eq!(tunnel.stats().expired_sessions, 1);
    assert_eq!(tunnel.peer.replay.len(), 0);
    let late = seal_raw(KEY_C2P, SESSION, 50, 1, 130_000, MessageType::Data, b"late");
    tunnel
        .inject_raw(SimDirection::Uplink, 1, late, 130_000)
        .unwrap();
    let events = tunnel.pump(130_000).unwrap();
    assert!(events.is_empty());
    assert!(tunnel.forwarded().is_empty());
}
