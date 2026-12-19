//! Healthy-path filtering and conservative single/duplication/adaptive selection.

use super::path::{PathHealth, RelayPath};
use crate::config::SchedulingPolicy;
use crate::error::{EngineError, Result};
use crate::probing::should_switch;

pub fn usable(path: &RelayPath, now_ms: u64, interval_ms: u64) -> bool {
    path.metrics.health == PathHealth::Healthy
        && path.metrics.samples >= 3
        && path.cooldown_until_ms <= now_ms
        && path
            .last_probe_ms
            .is_some_and(|last| now_ms.saturating_sub(last) <= interval_ms * 3)
}

pub fn select(
    paths: &[RelayPath],
    policy: SchedulingPolicy,
    cap: usize,
    now_ms: u64,
    interval_ms: u64,
) -> Result<Vec<u16>> {
    let mut healthy: Vec<&RelayPath> = paths
        .iter()
        .filter(|path| usable(path, now_ms, interval_ms))
        .collect();
    healthy.sort_by(|a, b| {
        a.metrics
            .score_ms
            .unwrap_or(f64::INFINITY)
            .total_cmp(&b.metrics.score_ms.unwrap_or(f64::INFINITY))
            .then(a.config.path_id.cmp(&b.config.path_id))
    });
    let Some(best) = healthy.first().copied() else {
        return Err(EngineError::new(
            "NoHealthyPath",
            "no configured path has fresh authenticated probe evidence",
        ));
    };
    let duplicate = match policy {
        SchedulingPolicy::SingleBest => false,
        SchedulingPolicy::ControlledDuplication => cap > 1,
        SchedulingPolicy::Adaptive => {
            cap > 1
                && (best.metrics.loss_ratio >= 0.02 || best.metrics.consecutive_failures > 0)
                && healthy.get(1).is_some_and(|candidate| {
                    should_switch(
                        best.metrics.score_ms.unwrap_or(f64::INFINITY),
                        candidate.metrics.score_ms.unwrap_or(f64::INFINITY),
                    ) || best.metrics.loss_ratio >= 0.05
                })
        }
    };
    let count = if duplicate { cap.min(healthy.len()) } else { 1 };
    Ok(healthy
        .into_iter()
        .take(count)
        .map(|path| path.config.path_id)
        .collect())
}
