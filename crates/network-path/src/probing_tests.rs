use crate::config::{PathConfig, SchedulingPolicy};
use crate::multipath::PathManager;

fn path(id: u16) -> PathConfig {
    PathConfig {
        path_id: id,
        local_bind: "127.0.0.1:0".parse().unwrap(),
        peer: format!("127.0.0.1:{}", 9000 + id).parse().unwrap(),
    }
}

#[test]
fn scoring_requires_samples_and_honors_failure_cooldown_recovery() {
    let mut manager = PathManager::new(
        vec![path(1), path(2)],
        SchedulingPolicy::SingleBest,
        1,
        5000,
    )
    .unwrap();
    assert!(manager.selected_paths(100).is_err());
    for (now, rtt) in [(1000, Some(20.0)), (1100, Some(20.0)), (1200, Some(20.0))] {
        manager.record_probe(1, rtt, now).unwrap();
    }
    for (now, rtt) in [(1000, Some(40.0)), (1100, Some(40.0)), (1200, Some(40.0))] {
        manager.record_probe(2, rtt, now).unwrap();
    }
    assert_eq!(manager.selected_paths(1300).unwrap(), vec![1]);
    manager.record_probe(1, None, 1400).unwrap();
    assert!(
        manager.selected_paths(1500).is_ok(),
        "second path remains healthy"
    );
    assert_eq!(manager.selected_paths(1500).unwrap(), vec![2]);
    manager.record_probe(1, Some(10.0), 2000).unwrap();
    manager.record_probe(1, Some(10.0), 2100).unwrap();
    assert_eq!(manager.paths()[0].metrics.consecutive_failures, 0);
}

#[test]
fn duplication_is_limited_and_adaptive_starts_single() {
    let mut manager =
        PathManager::new(vec![path(1), path(2)], SchedulingPolicy::Adaptive, 2, 5000).unwrap();
    for id in [1, 2] {
        for now in [1000, 1100, 1200] {
            manager.record_probe(id, Some(20.0), now).unwrap();
        }
    }
    assert_eq!(manager.selected_paths(1300).unwrap(), vec![1]);
    manager.record_probe(1, None, 1400).unwrap();
    let selected = manager.selected_paths(1500).unwrap();
    assert!(selected.len() <= 2);
}

#[test]
fn stale_measurements_do_not_keep_a_path_healthy() {
    let mut manager =
        PathManager::new(vec![path(1)], SchedulingPolicy::SingleBest, 1, 1000).unwrap();
    for now in [1000, 1100, 1200] {
        manager.record_probe(1, Some(10.0), now).unwrap();
    }
    assert!(manager.selected_paths(5000).is_err());
    manager.mark_stale(5000);
    assert!(manager.selected_paths(5000).is_err());
}
