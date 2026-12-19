//! Configured path identity and measured path-level health state.

use crate::config::PathConfig;
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathHealth {
    Unknown,
    Healthy,
    Cooldown,
    Recovering,
    Stale,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathMetrics {
    pub rtt_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub loss_ratio: f64,
    pub probe_success_ratio: f64,
    pub samples: u32,
    pub consecutive_failures: u32,
    pub last_success_unix_ms: Option<u64>,
    pub last_data_unix_ms: Option<u64>,
    pub score_ms: Option<f64>,
    pub health: PathHealth,
}

impl Default for PathMetrics {
    fn default() -> Self {
        Self {
            rtt_ms: None,
            jitter_ms: None,
            loss_ratio: 0.0,
            probe_success_ratio: 0.0,
            samples: 0,
            consecutive_failures: 0,
            last_success_unix_ms: None,
            last_data_unix_ms: None,
            score_ms: None,
            health: PathHealth::Unknown,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RelayPath {
    pub config: PathConfig,
    pub metrics: PathMetrics,
    pub(crate) rtt_ewma: crate::probing::Ewma,
    pub(crate) jitter_ewma: crate::probing::Ewma,
    pub(crate) success_ewma: crate::probing::Ewma,
    pub(crate) recovery_successes: u32,
    pub(crate) cooldown_until_ms: u64,
    pub(crate) last_probe_ms: Option<u64>,
    pub(crate) last_rtt: Option<f64>,
    pub(crate) last_activity: Option<Instant>,
}

impl RelayPath {
    pub fn new(config: PathConfig) -> Self {
        Self {
            config,
            metrics: PathMetrics::default(),
            rtt_ewma: crate::probing::Ewma::default(),
            jitter_ewma: crate::probing::Ewma::default(),
            success_ewma: crate::probing::Ewma::default(),
            recovery_successes: 0,
            cooldown_until_ms: 0,
            last_probe_ms: None,
            last_rtt: None,
            last_activity: None,
        }
    }

    pub fn record_data(&mut self, now_ms: u64) {
        self.metrics.last_data_unix_ms = Some(now_ms);
        self.last_activity = Some(Instant::now());
    }
}
