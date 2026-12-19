//! Validated scenario configuration for the deterministic simulator.

use super::super::link::{LinkProfile, MAX_SIM_PATHS};
use crate::config::{validate_relay_endpoints, PathConfig, ResourceLimits, SchedulingPolicy};
use crate::error::{EngineError, Result};
use std::collections::HashSet;
use std::net::SocketAddr;

#[derive(Debug, Clone)]
pub struct SimConfig {
    pub seed: u64,
    pub session_id: Option<u64>,
    pub client_to_peer_key: [u8; 32],
    pub peer_to_client_key: [u8; 32],
    pub destination: SocketAddr,
    pub paths: Vec<PathConfig>,
    pub links: Vec<(u16, LinkProfile)>,
    pub policy: SchedulingPolicy,
    pub duplication_cap: usize,
    pub limits: ResourceLimits,
}

impl SimConfig {
    pub fn validate(&self) -> Result<()> {
        self.limits.validate()?;
        if self.session_id == Some(0) {
            return Err(EngineError::invalid("simulated session ID cannot be zero"));
        }
        if self.destination.port() == 0
            || self.destination.ip().is_unspecified()
            || self.destination.ip().is_multicast()
        {
            return Err(EngineError::invalid(
                "simulated destination must be a specified unicast endpoint",
            ));
        }
        if self.paths.is_empty()
            || self.paths.len() > self.limits.max_paths
            || self.paths.len() > MAX_SIM_PATHS
            || self.links.len() != self.paths.len()
        {
            return Err(EngineError::invalid(
                "simulator requires 1-4 paths with one matching link profile each",
            ));
        }
        if self.duplication_cap == 0 || self.duplication_cap > self.paths.len().min(2) {
            return Err(EngineError::invalid(
                "simulator duplication cap must be 1-2 and within the path count",
            ));
        }
        let mut path_ids = HashSet::new();
        for path in &self.paths {
            validate_relay_endpoints(path.local_bind, path.peer)?;
            if !path.peer.ip().is_loopback() || !path_ids.insert(path.path_id) {
                return Err(EngineError::invalid(
                    "simulator path IDs must be unique and peers loopback-only",
                ));
            }
        }
        let mut link_ids = HashSet::new();
        for (path_id, profile) in &self.links {
            if !path_ids.contains(path_id) || !link_ids.insert(*path_id) {
                return Err(EngineError::invalid(
                    "simulator links must match configured paths exactly once",
                ));
            }
            profile.validate()?;
        }
        Ok(())
    }
}
