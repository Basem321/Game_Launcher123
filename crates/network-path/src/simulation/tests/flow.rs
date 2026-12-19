use super::*;
use crate::config::SchedulingPolicy;
use crate::multipath::PathHealth;

#[test]
fn setup_data_and_teardown_lifecycle() {
    let mut tunnel = tunnel(
        7,
        vec![(1, link(10, 0, 0))],
        SchedulingPolicy::SingleBest,
        1,
    );
    expect_error(tunnel.send_data(b"early", 1_000), "SessionNotEstablished");
    let events = establish(&mut tunnel, 10).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::SetupAccepted { .. }
    )));
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::SessionEstablished { .. }
    )));
    assert!(tunnel.stats().established);
    expect_error(tunnel.establish(1_030), "SessionAlreadyStarted");
    expect_error(tunnel.send_data(b"no-probes", 1_030), "NoHealthyPath");
    for start in [1_100u64, 2_100, 3_100] {
        let _ = probe_events(&mut tunnel, 1, start, 10).unwrap();
    }

    let report = tunnel.send_data(b"hello", 3_200).unwrap();
    assert_eq!(report.selected_paths, vec![1]);
    assert_eq!(report.copies_scheduled, 1);
    assert_eq!(report.sequence, 5);
    let events = tunnel.pump(3_210).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::Forwarded {
            path_id: 1,
            bytes: 5
        }
    )));
    assert_eq!(tunnel.forwarded(), &[b"hello".to_vec()]);
    assert_eq!(tunnel.stats().datagrams_forwarded, 1);

    expect_error(tunnel.send_data(&vec![0u8; 1_201], 3_220), "InvalidLength");
    tunnel.teardown(3_300).unwrap();
    let events = tunnel.pump(3_310).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::Teardown { .. }
    )));
    assert!(tunnel.stats().closed);
    assert_eq!(tunnel.stats().teardowns, 1);
    expect_error(tunnel.send_data(b"late", 3_320), "SessionClosed");
    expect_error(tunnel.send_probe(1, 3_320), "SessionClosed");
    expect_error(tunnel.teardown(3_320), "SessionClosed");
    expect_error(tunnel.rotate_keys([1; 32], [2; 32]), "SessionClosed");
}

#[test]
fn probes_score_health_and_pick_the_lowest_cost_path() {
    let mut tunnel = tunnel(
        3,
        vec![(1, link(10, 0, 0)), (2, link(30, 0, 0))],
        SchedulingPolicy::SingleBest,
        2,
    );
    establish(&mut tunnel, 10).unwrap();
    expect_error(tunnel.send_data(b"no-evidence", 1_030), "NoHealthyPath");

    for round in 0..3u64 {
        let base = 1_200 + round * 1_000;
        let first = probe_events(&mut tunnel, 1, base, 10).unwrap();
        let result = first
            .iter()
            .find_map(|event| match event {
                SimEvent::ProbeResult {
                    path_id: 1,
                    rtt_ms,
                    health,
                    ..
                } => Some((*rtt_ms, *health)),
                _ => None,
            })
            .expect("path 1 probe result");
        assert_eq!(result.0, Some(20.0));
        let expected_health = if round == 2 {
            PathHealth::Healthy
        } else {
            PathHealth::Recovering
        };
        assert_eq!(result.1, expected_health);
        let second = probe_events(&mut tunnel, 2, base + 5, 30).unwrap();
        assert!(has_event(&second, |event| matches!(
            event,
            SimEvent::ProbeResult { path_id: 2, rtt_ms: Some(rtt), .. } if (*rtt - 60.0).abs() < 0.001
        )));
    }
    assert_eq!(tunnel.healthy_paths(3_500), 2);
    let scores: Vec<f64> = tunnel
        .paths()
        .iter()
        .map(|path| path.metrics.score_ms.unwrap())
        .collect();
    assert!(scores[0] < scores[1], "measured score drives selection");
    let report = tunnel.send_data(b"best-path", 3_500).unwrap();
    assert_eq!(report.selected_paths, vec![1]);
    let events = tunnel.pump(3_510).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::Forwarded { path_id: 1, .. }
    )));
}

#[test]
fn failure_cooldown_requires_two_recovery_probes_and_blocks_sending() {
    let mut tunnel = tunnel(
        5,
        vec![(1, link(10, 0, 0))],
        SchedulingPolicy::SingleBest,
        1,
    );
    establish(&mut tunnel, 10).unwrap();
    for round in 0..3u64 {
        let _ = probe_events(&mut tunnel, 1, 1_200 + round * 1_000, 10).unwrap();
    }
    assert_eq!(tunnel.healthy_paths(3_500), 1);

    tunnel.network.set_profile(1, link(10, 1_000, 0)).unwrap();
    assert!(tunnel.send_probe(1, 4_200).unwrap().is_some());
    assert!(tunnel.pump(4_200).unwrap().is_empty());
    let events = tunnel.pump(5_001).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::ProbeResult {
            rtt_ms: None,
            health: PathHealth::Cooldown,
            ..
        }
    )));
    expect_error(tunnel.send_data(b"blocked", 5_010), "NoHealthyPath");
    assert_eq!(tunnel.stats().probes_failed, 1);

    tunnel.network.set_profile(1, link(10, 0, 0)).unwrap();
    for start in [5_010u64, 6_010] {
        let events = probe_events(&mut tunnel, 1, start, 10).unwrap();
        assert!(has_event(&events, |event| matches!(
            event,
            SimEvent::ProbeResult {
                rtt_ms: Some(_),
                health: PathHealth::Cooldown,
                ..
            }
        )));
    }
    expect_error(tunnel.send_data(b"still-cooling", 6_050), "NoHealthyPath");

    let events = probe_events(&mut tunnel, 1, 10_010, 10).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::ProbeResult {
            rtt_ms: Some(_),
            health: PathHealth::Healthy,
            ..
        }
    )));
    let report = tunnel.send_data(b"recovered", 10_040).unwrap();
    assert_eq!(report.selected_paths, vec![1]);
    assert!(has_event(&tunnel.pump(10_050).unwrap(), |event| matches!(
        event,
        SimEvent::Forwarded { .. }
    )));
}

#[test]
fn adaptive_starts_single_and_duplicates_only_under_measured_impairment() {
    let mut tunnel = tunnel(
        11,
        vec![(1, link(10, 0, 0)), (2, link(30, 0, 0))],
        SchedulingPolicy::Adaptive,
        2,
    );
    establish(&mut tunnel, 10).unwrap();
    for round in 0..3u64 {
        let base = 1_200 + round * 1_000;
        let _ = probe_events(&mut tunnel, 1, base, 10).unwrap();
        let _ = probe_events(&mut tunnel, 2, base + 5, 30).unwrap();
    }
    let initial = tunnel.send_data(b"single", 3_500).unwrap();
    assert_eq!(initial.selected_paths, vec![1]);
    assert_eq!(initial.copies_scheduled, 1);
    let first_events = tunnel.pump(3_510).unwrap();
    assert!(has_event(&first_events, |event| matches!(
        event,
        SimEvent::Forwarded { .. }
    )));

    tunnel.network.set_profile(1, link(10, 1_000, 0)).unwrap();
    assert!(tunnel.send_probe(1, 4_200).unwrap().is_some());
    assert!(tunnel.pump(4_200).unwrap().is_empty());
    assert!(has_event(&tunnel.pump(5_001).unwrap(), |event| matches!(
        event,
        SimEvent::ProbeResult { rtt_ms: None, .. }
    )));
    tunnel.network.set_profile(1, link(10, 0, 0)).unwrap();
    for start in [5_010u64, 6_010] {
        let _ = probe_events(&mut tunnel, 1, start, 10).unwrap();
    }
    assert_eq!(tunnel.healthy_paths(6_050), 1);
    let recovery = probe_events(&mut tunnel, 1, 10_010, 10).unwrap();
    assert!(has_event(&recovery, |event| matches!(
        event,
        SimEvent::ProbeResult {
            path_id: 1,
            health: PathHealth::Healthy,
            ..
        }
    )));
    assert_eq!(tunnel.healthy_paths(10_040), 2);
    let best_loss = tunnel.paths()[0].metrics.loss_ratio;
    assert!(
        best_loss >= 0.05,
        "measured impairment drives adaptive duplication"
    );

    let report = tunnel.send_data(b"adaptive", 10_040).unwrap();
    assert_eq!(report.selected_paths, vec![1, 2]);
    assert_eq!(report.copies_scheduled, 2);
    assert!(tunnel
        .pump(10_050)
        .unwrap()
        .iter()
        .any(|event| matches!(event, SimEvent::Forwarded { path_id: 1, .. })));
    let later = tunnel.pump(10_070).unwrap();
    assert!(has_event(&later, |event| matches!(
        event,
        SimEvent::DuplicateDropped { path_id: 2, .. }
    )));
    assert_eq!(tunnel.forwarded().len(), 2);
    assert_eq!(tunnel.stats().duplicates_dropped, 1);
}

#[test]
fn controlled_duplication_uses_cap_and_dedups_before_forwarding() {
    let mut tunnel = tunnel(
        9,
        vec![(1, link(20, 0, 0)), (2, link(20, 0, 0))],
        SchedulingPolicy::ControlledDuplication,
        2,
    );
    establish(&mut tunnel, 20).unwrap();
    for round in 0..3u64 {
        let base = 1_200 + round * 1_000;
        let _ = probe_events(&mut tunnel, 1, base, 20).unwrap();
        let _ = probe_events(&mut tunnel, 2, base + 5, 20).unwrap();
    }
    assert_eq!(tunnel.healthy_paths(3_500), 2);
    let report = tunnel.send_data(b"duplicate-me", 3_500).unwrap();
    assert_eq!(report.selected_paths, vec![1, 2]);
    assert_eq!(report.copies_scheduled, 2);
    let events = tunnel.pump(3_520).unwrap();
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::Forwarded { .. }
    )));
    assert!(has_event(&events, |event| matches!(
        event,
        SimEvent::DuplicateDropped { .. }
    )));
    assert_eq!(tunnel.forwarded(), &[b"duplicate-me".to_vec()]);
    assert_eq!(tunnel.stats().datagrams_forwarded, 1);
    assert_eq!(tunnel.stats().duplicates_dropped, 1);
}
