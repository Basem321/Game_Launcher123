//! Probe updates and an expected-milliseconds path score.

use crate::multipath::{PathHealth, RelayPath};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathScore {
    pub score_ms: f64,
    pub rtt_ms: f64,
    pub jitter_ms: f64,
    pub expected_loss_delay_ms: f64,
    pub reliability_penalty_ms: f64,
}

pub fn score_path(path: &RelayPath) -> Option<PathScore> {
    let rtt = path.rtt_ewma.value()?;
    let jitter = path.jitter_ewma.value().unwrap_or(0.0);
    let loss = path.metrics.loss_ratio.clamp(0.0, 0.9999);
    let failure_ratio = 1.0 - path.success_ewma.value().unwrap_or(0.0).clamp(0.0, 1.0);
    let expected_loss = rtt * loss / (1.0 - loss).max(0.01);
    let reliability = rtt * failure_ratio;
    Some(PathScore {
        score_ms: rtt + jitter + expected_loss + reliability,
        rtt_ms: rtt,
        jitter_ms: jitter,
        expected_loss_delay_ms: expected_loss,
        reliability_penalty_ms: reliability,
    })
}

pub fn record_probe(path: &mut RelayPath, rtt_ms: Option<f64>, now_ms: u64, interval_ms: u64) {
    path.last_probe_ms = Some(now_ms);
    match rtt_ms.filter(|value| value.is_finite() && *value >= 0.0) {
        Some(rtt) => {
            if let Some(previous) = path.last_rtt {
                path.jitter_ewma.push((rtt - previous).abs());
            }
            path.last_rtt = Some(rtt);
            path.rtt_ewma.push(rtt);
            path.success_ewma.push(1.0);
            path.metrics.samples = path.metrics.samples.saturating_add(1);
            path.metrics.consecutive_failures = 0;
            path.metrics.last_success_unix_ms = Some(now_ms);
            path.recovery_successes = path.recovery_successes.saturating_add(1);
            if path.metrics.samples >= 3
                && path.recovery_successes >= 2
                && path.cooldown_until_ms <= now_ms
            {
                path.metrics.health = PathHealth::Healthy;
            } else if path.cooldown_until_ms > now_ms {
                path.metrics.health = PathHealth::Cooldown;
            } else {
                path.metrics.health = PathHealth::Recovering;
            }
        }
        None => {
            path.success_ewma.push(0.0);
            path.metrics.consecutive_failures = path.metrics.consecutive_failures.saturating_add(1);
            path.recovery_successes = 0;
            path.cooldown_until_ms = now_ms.saturating_add(5000);
            path.metrics.health = PathHealth::Cooldown;
        }
    }
    path.metrics.probe_success_ratio = path.success_ewma.value().unwrap_or(0.0).clamp(0.0, 1.0);
    path.metrics.loss_ratio = 1.0 - path.metrics.probe_success_ratio;
    path.metrics.rtt_ms = path.rtt_ewma.value();
    path.metrics.jitter_ms = path.jitter_ewma.value();
    if path
        .last_probe_ms
        .is_some_and(|last| now_ms.saturating_sub(last) > interval_ms * 3)
    {
        path.metrics.health = PathHealth::Stale;
    }
}
