use super::super::link::{
    DeterministicNetwork, LinkProfile, SimDatagram, SimDirection, MAX_SIM_QUEUE,
};
use super::super::scenario::run_reference_scenario;
use super::super::tunnel::{SimConfig, SimulatedTunnel};
use super::*;
use crate::config::SchedulingPolicy;

#[test]
fn link_validation_and_impairment_bounds() {
    assert!(link(20, 0, 0).validate().is_ok());
    for bad in [
        LinkProfile {
            latency_ms: 1_001,
            ..Default::default()
        },
        LinkProfile {
            latency_ms: 10,
            jitter_ms: 11,
            ..Default::default()
        },
        LinkProfile {
            loss_per_mille: 1_001,
            ..Default::default()
        },
        LinkProfile {
            duplicate_per_mille: 1_001,
            ..Default::default()
        },
    ] {
        assert!(bad.validate().is_err());
    }
    assert!(DeterministicNetwork::new(1, &[]).is_err());
    assert!(DeterministicNetwork::new(1, &[(0, LinkProfile::default())]).is_err());
    let duplicate_ids = [(1, LinkProfile::default()), (1, LinkProfile::default())];
    assert!(DeterministicNetwork::new(1, &duplicate_ids).is_err());
}

#[test]
fn loss_duplication_delay_and_queue_are_bounded_and_deterministic() {
    let lossy = link(20, 1_000, 0);
    let mut net = DeterministicNetwork::new(1, &[(1, lossy)]).unwrap();
    assert_eq!(net.send(SimDirection::Uplink, 1, vec![1], 0).unwrap(), 0);
    assert_eq!(net.stats().dropped, 1);
    assert!(net.drain_ready(SimDirection::Uplink, 10_000).is_empty());

    let duplicate = LinkProfile {
        latency_ms: 10,
        jitter_ms: 0,
        loss_per_mille: 0,
        duplicate_per_mille: 1_000,
    };
    let mut net = DeterministicNetwork::new(1, &[(1, duplicate)]).unwrap();
    assert_eq!(net.send(SimDirection::Uplink, 1, vec![1], 100).unwrap(), 2);
    assert_eq!(net.stats().duplicated, 1);
    assert_eq!(net.drain_ready(SimDirection::Uplink, 109).len(), 0);
    let ready = net.drain_ready(SimDirection::Uplink, 110);
    assert_eq!(ready.len(), 2);
    assert!(ready.iter().all(|datagram| datagram.deliver_ms == 110));

    let slow = LinkProfile {
        latency_ms: 1_000,
        jitter_ms: 0,
        loss_per_mille: 0,
        duplicate_per_mille: 0,
    };
    let mut net = DeterministicNetwork::new(1, &[(1, slow)]).unwrap();
    for _ in 0..MAX_SIM_QUEUE {
        assert_eq!(net.send(SimDirection::Uplink, 1, vec![7], 0).unwrap(), 1);
    }
    assert_eq!(net.send(SimDirection::Uplink, 1, vec![7], 0).unwrap(), 0);
    assert_eq!(net.stats().queue_dropped, 1);
    assert_eq!(net.pending(SimDirection::Uplink), MAX_SIM_QUEUE);
    assert_eq!(
        net.drain_ready(SimDirection::Uplink, 1_000).len(),
        MAX_SIM_QUEUE
    );
}

#[test]
fn seeded_jitter_can_reorder_and_is_reproducible() {
    let profile = LinkProfile {
        latency_ms: 10,
        jitter_ms: 10,
        loss_per_mille: 0,
        duplicate_per_mille: 0,
    };
    let mut reordered_seed = None;
    for seed in 1..=50u64 {
        let mut net = DeterministicNetwork::new(seed, &[(1, profile)]).unwrap();
        net.send(SimDirection::Uplink, 1, b"first".to_vec(), 0)
            .unwrap();
        net.send(SimDirection::Uplink, 1, b"second".to_vec(), 0)
            .unwrap();
        let ready = net.drain_ready(SimDirection::Uplink, 30);
        assert_eq!(ready.len(), 2);
        assert!(ready
            .iter()
            .all(|datagram| (10..=20).contains(&datagram.deliver_ms)));
        if ready[0].payload == b"second" {
            reordered_seed = Some(seed);
            break;
        }
    }
    let seed = reordered_seed.expect("jitter provides deterministic reordering");
    let run = || {
        let mut net = DeterministicNetwork::new(seed, &[(1, profile)]).unwrap();
        net.send(SimDirection::Uplink, 1, b"first".to_vec(), 0)
            .unwrap();
        net.send(SimDirection::Uplink, 1, b"second".to_vec(), 0)
            .unwrap();
        net.drain_ready(SimDirection::Uplink, 30)
    };
    assert_eq!(run(), run());

    let mut queue = DeterministicNetwork::new(seed, &[(1, profile)]).unwrap();
    queue
        .inject(
            SimDirection::Downlink,
            SimDatagram {
                path_id: 1,
                payload: vec![1],
                deliver_ms: 50,
            },
        )
        .unwrap();
    assert!(queue.drain_ready(SimDirection::Downlink, 49).is_empty());
    assert_eq!(queue.drain_ready(SimDirection::Downlink, 50).len(), 1);
}

#[test]
fn configuration_validation_rejects_unsafe_or_inconsistent_scenarios() {
    let valid = || {
        config(
            1,
            vec![(1, link(10, 0, 0))],
            SchedulingPolicy::SingleBest,
            1,
        )
    };
    SimulatedTunnel::new(valid()).unwrap();
    expect_error(
        SimulatedTunnel::new(SimConfig {
            session_id: Some(0),
            ..valid()
        }),
        "InvalidConfiguration",
    );
    expect_error(
        SimulatedTunnel::new(SimConfig {
            destination: "0.0.0.0:27015".parse().unwrap(),
            ..valid()
        }),
        "InvalidConfiguration",
    );
    expect_error(
        SimulatedTunnel::new(SimConfig {
            duplication_cap: 0,
            ..valid()
        }),
        "InvalidConfiguration",
    );
    expect_error(
        SimulatedTunnel::new(SimConfig {
            duplication_cap: 2,
            ..valid()
        }),
        "InvalidConfiguration",
    );
    expect_error(
        SimulatedTunnel::new(SimConfig {
            links: Vec::new(),
            ..valid()
        }),
        "InvalidConfiguration",
    );
    let mut remote = valid();
    remote.paths[0].peer = "192.0.2.10:9000".parse().unwrap();
    expect_error(SimulatedTunnel::new(remote), "InvalidConfiguration");
    let mut public_bind = valid();
    public_bind.paths[0].local_bind = "0.0.0.0:9000".parse().unwrap();
    expect_error(SimulatedTunnel::new(public_bind), "InvalidConfiguration");
    let mut duplicate_link = valid();
    duplicate_link.links = vec![(1, link(10, 0, 0)), (1, link(10, 0, 0))];
    duplicate_link.paths.push(path(2));
    expect_error(SimulatedTunnel::new(duplicate_link), "InvalidConfiguration");
    let mut lost_link = valid();
    lost_link.links[0].1 = link(10, 1_001, 0);
    expect_error(SimulatedTunnel::new(lost_link), "InvalidConfiguration");
}

#[test]
fn reference_scenario_is_deterministic_and_honest_for_each_policy() {
    let first = run_reference_scenario(42, SchedulingPolicy::SingleBest).unwrap();
    let repeated = run_reference_scenario(42, SchedulingPolicy::SingleBest).unwrap();
    assert_eq!(first, repeated);
    assert!(first.note.contains("simulation only"));
    assert_eq!(first.selected_paths, vec![1]);
    assert_eq!(first.healthy_paths, 2);
    assert_eq!(first.forwarded_messages, 2);
    assert_eq!(first.forwarded_bytes, 40);
    assert_eq!(first.stats.teardowns, 1);
    assert_eq!(first.stats.duplicates_dropped, 0);
    assert_eq!(first.stats.copies_scheduled, 2);

    let adaptive = run_reference_scenario(42, SchedulingPolicy::Adaptive).unwrap();
    assert_eq!(adaptive.selected_paths, vec![1]);
    assert_eq!(adaptive.forwarded_messages, 2);

    let duplicated = run_reference_scenario(42, SchedulingPolicy::ControlledDuplication).unwrap();
    assert_eq!(duplicated.selected_paths, vec![1, 2]);
    assert_eq!(duplicated.forwarded_messages, 2);
    assert_eq!(duplicated.forwarded_bytes, 40);
    assert_eq!(duplicated.stats.duplicates_dropped, 2);
    assert_eq!(duplicated.stats.copies_scheduled, 4);
    assert_eq!(duplicated.stats.auth_failures, 0);
}
