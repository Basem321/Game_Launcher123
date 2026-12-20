//! Dual-path direct/relay selection with score hysteresis and fail-open.

use crate::config::{PathConfig, SchedulingPolicy};
use crate::error::Result;
use crate::multipath::{PathHealth, PathManager};
use crate::probing::should_switch;
use serde::{Deserialize, Serialize};

pub const DIRECT_PATH_ID: u16 = 1;
pub const RELAY_PATH_ID: u16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivePath {
    Direct,
    Relay,
}

#[derive(Debug, Clone)]
pub struct DualPathSelector {
    manager: PathManager,
    active: ActivePath,
    probe_interval_ms: u64,
}

impl DualPathSelector {
    pub fn new(probe_interval_ms: u64) -> Result<Self> {
        let interval = probe_interval_ms.clamp(100, 60_000);
        let paths = vec![
            PathConfig {
                path_id: DIRECT_PATH_ID,
                local_bind: "127.0.0.1:0".parse().expect("static loopback bind"),
                peer: "127.0.0.1:1".parse().expect("static loopback peer"),
            },
            PathConfig {
                path_id: RELAY_PATH_ID,
                local_bind: "127.0.0.1:0".parse().expect("static loopback bind"),
                peer: "127.0.0.1:2".parse().expect("static loopback peer"),
            },
        ];
        let manager = PathManager::new(paths, SchedulingPolicy::SingleBest, 1, interval)?;
        Ok(Self {
            manager,
            active: ActivePath::Direct,
            probe_interval_ms: interval,
        })
    }

    pub fn active(&self) -> ActivePath {
        self.active
    }

    pub fn record_direct_probe(&mut self, rtt_ms: Option<f64>, now_ms: u64) -> Result<()> {
        self.manager.record_probe(DIRECT_PATH_ID, rtt_ms, now_ms)
    }

    pub fn record_relay_probe(&mut self, rtt_ms: Option<f64>, now_ms: u64) -> Result<()> {
        self.manager.record_probe(RELAY_PATH_ID, rtt_ms, now_ms)?;
        // A failed authenticated relay probe moves to direct immediately,
        // within the same probe interval, without waiting for recovery.
        if rtt_ms.is_none() && self.active == ActivePath::Relay {
            self.active = ActivePath::Direct;
        }
        Ok(())
    }

    /// Recomputes the active path. Any unusable relay or missing evidence
    /// fails open to direct; clearing the hysteresis margin is required to
    /// switch between two healthy paths.
    pub fn select(&mut self, now_ms: u64) -> ActivePath {
        let paths = self.manager.paths();
        let direct = paths
            .iter()
            .find(|path| path.config.path_id == DIRECT_PATH_ID);
        let relay = paths
            .iter()
            .find(|path| path.config.path_id == RELAY_PATH_ID);
        let direct_usable = direct.is_some_and(|path| self.usable(path, now_ms));
        let relay_usable = relay.is_some_and(|path| self.usable(path, now_ms));
        // Direct is the baseline: if direct evidence is missing/unusable, stay
        // on direct (fail-open) rather than forcing traffic through the relay.
        self.active = match (direct_usable, relay_usable) {
            (true, true) => {
                let direct_score = direct
                    .and_then(|path| path.metrics.score_ms)
                    .unwrap_or(f64::INFINITY);
                let relay_score = relay
                    .and_then(|path| path.metrics.score_ms)
                    .unwrap_or(f64::INFINITY);
                match self.active {
                    ActivePath::Direct if should_switch(direct_score, relay_score) => {
                        ActivePath::Relay
                    }
                    ActivePath::Relay if should_switch(relay_score, direct_score) => {
                        ActivePath::Direct
                    }
                    current => current,
                }
            }
            _ => ActivePath::Direct,
        };
        self.active
    }

    fn usable(&self, path: &crate::multipath::RelayPath, now_ms: u64) -> bool {
        path.metrics.health == PathHealth::Healthy
            && path.metrics.samples >= 3
            && path.cooldown_until_ms <= now_ms
            && path
                .last_probe_ms
                .is_some_and(|last| now_ms.saturating_sub(last) <= self.probe_interval_ms * 3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(
        selector: &mut DualPathSelector,
        count: usize,
        direct: Option<f64>,
        relay: Option<f64>,
        start: u64,
    ) -> u64 {
        let mut now = start;
        for _ in 0..count {
            selector.record_direct_probe(direct, now).unwrap();
            selector.record_relay_probe(relay, now).unwrap();
            now += 1000;
        }
        now - 1000
    }

    #[test]
    fn hysteresis_requires_a_clear_margin_before_switching() {
        let mut selector = DualPathSelector::new(1000).unwrap();
        let now = run(&mut selector, 3, Some(100.0), Some(20.0), 1000);
        assert_eq!(selector.select(now), ActivePath::Relay);
        let now = run(&mut selector, 10, Some(5.0), Some(60.0), now + 1000);
        assert_eq!(selector.select(now), ActivePath::Direct);
        let now = run(&mut selector, 10, Some(100.0), Some(97.0), now + 1000);
        assert_eq!(selector.select(now), ActivePath::Direct, "margin not met");
        let now = run(&mut selector, 10, Some(100.0), Some(40.0), now + 1000);
        assert_eq!(selector.select(now), ActivePath::Relay);
    }

    #[test]
    fn relay_failure_fails_open_immediately_and_recovers_conservatively() {
        let mut selector = DualPathSelector::new(1000).unwrap();
        let now = run(&mut selector, 3, Some(20.0), Some(10.0), 1000);
        assert_eq!(selector.select(now), ActivePath::Relay);
        selector.record_relay_probe(None, 4000).unwrap();
        assert_eq!(selector.active(), ActivePath::Direct);
        assert_eq!(selector.select(4000), ActivePath::Direct);
        // Recovery needs cooldown expiry, two successes, and a clear margin.
        let now = run(&mut selector, 3, Some(20.0), Some(18.0), 10_000);
        assert_eq!(selector.select(now), ActivePath::Direct);
        let now = run(&mut selector, 6, Some(20.0), Some(2.0), now + 1000);
        assert_eq!(selector.select(now), ActivePath::Relay);
    }

    #[test]
    fn missing_or_stale_evidence_never_claims_relay() {
        let mut no_direct = DualPathSelector::new(1000).unwrap();
        let now = run(&mut no_direct, 3, None, Some(10.0), 1000);
        assert_eq!(no_direct.select(now), ActivePath::Direct, "missing direct");
        let mut selector = DualPathSelector::new(1000).unwrap();
        let now = run(&mut selector, 3, Some(30.0), Some(10.0), 1000);
        assert_eq!(selector.select(now), ActivePath::Relay);
        assert_eq!(selector.select(20_000), ActivePath::Direct, "stale probes");
    }
}
