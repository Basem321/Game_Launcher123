//! Bounded path collection, probe updates, and scheduling policy evaluation.

use super::path::{PathHealth, RelayPath};
use super::scheduler;
use crate::config::{PathConfig, SchedulingPolicy};
use crate::error::{EngineError, Result};
use crate::probing::{record_probe, score_path};

#[derive(Debug, Clone)]
pub struct PathManager {
    paths: Vec<RelayPath>,
    policy: SchedulingPolicy,
    duplication_cap: usize,
    probe_interval_ms: u64,
}

impl PathManager {
    pub fn new(
        configs: Vec<PathConfig>,
        policy: SchedulingPolicy,
        duplication_cap: usize,
        probe_interval_ms: u64,
    ) -> Result<Self> {
        if configs.is_empty() || configs.len() > 4 || duplication_cap == 0 || duplication_cap > 2 {
            return Err(EngineError::invalid(
                "path manager requires 1-4 paths and a duplication cap of 1-2",
            ));
        }
        Ok(Self {
            paths: configs.into_iter().map(RelayPath::new).collect(),
            policy,
            duplication_cap,
            probe_interval_ms,
        })
    }

    pub fn paths(&self) -> &[RelayPath] {
        &self.paths
    }

    pub fn paths_mut(&mut self) -> &mut [RelayPath] {
        &mut self.paths
    }

    pub fn record_probe(&mut self, path_id: u16, rtt_ms: Option<f64>, now_ms: u64) -> Result<()> {
        let interval = self.probe_interval_ms;
        let path = self
            .paths
            .iter_mut()
            .find(|path| path.config.path_id == path_id)
            .ok_or_else(|| EngineError::new("UnknownPath", "path ID is not configured"))?;
        record_probe(path, rtt_ms, now_ms, interval);
        path.metrics.score_ms = score_path(path).map(|score| score.score_ms);
        Ok(())
    }

    pub fn selected_paths(&mut self, now_ms: u64) -> Result<Vec<u16>> {
        for path in &mut self.paths {
            path.metrics.score_ms = score_path(path).map(|score| score.score_ms);
        }
        scheduler::select(
            &self.paths,
            self.policy,
            self.duplication_cap,
            now_ms,
            self.probe_interval_ms,
        )
    }

    pub fn healthy_count(&self, now_ms: u64) -> usize {
        self.paths
            .iter()
            .filter(|path| scheduler::usable(path, now_ms, self.probe_interval_ms))
            .count()
    }

    pub fn mark_stale(&mut self, now_ms: u64) {
        for path in &mut self.paths {
            if path.metrics.samples > 0
                && path
                    .last_probe_ms
                    .is_some_and(|last| now_ms.saturating_sub(last) > self.probe_interval_ms * 3)
            {
                path.metrics.health = PathHealth::Stale;
            }
        }
    }
}
