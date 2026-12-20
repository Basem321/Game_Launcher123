//! Versioned relay and game integration profiles.

use super::{
    validate_relay_endpoints, EngineConfig, IntegrationKind, NetworkMode, ResourceLimits,
    SchedulingPolicy,
};
use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::SocketAddr;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathConfig {
    pub path_id: u16,
    pub local_bind: SocketAddr,
    pub peer: SocketAddr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RelayProfile {
    pub name: String,
    pub secret_ref: String,
    pub previous_secret_ref: Option<String>,
    pub paths: Vec<PathConfig>,
    pub scheduling: SchedulingPolicy,
    pub max_duplication_paths: usize,
}

impl Default for RelayProfile {
    fn default() -> Self {
        Self {
            name: String::new(),
            secret_ref: String::new(),
            previous_secret_ref: None,
            paths: Vec::new(),
            scheduling: SchedulingPolicy::SingleBest,
            max_duplication_paths: 1,
        }
    }
}

impl RelayProfile {
    pub fn validate(&self, limits: &ResourceLimits) -> Result<()> {
        if !valid_label(&self.name) || !valid_label(&self.secret_ref) {
            return Err(EngineError::invalid(
                "relay name and secret reference must be 1-64 ASCII letters, digits, '-' or '_'",
            ));
        }
        if self.paths.is_empty()
            || self.paths.len() > limits.max_paths
            || self.max_duplication_paths == 0
            || self.max_duplication_paths > self.paths.len().min(2)
        {
            return Err(EngineError::invalid(
                "relay paths or duplication cap are outside configured limits",
            ));
        }
        let mut ids = HashSet::new();
        let mut peers = HashSet::new();
        for path in &self.paths {
            if path.path_id == 0
                || path.peer.port() == 0
                || !ids.insert(path.path_id)
                || !peers.insert(path.peer)
            {
                return Err(EngineError::invalid(
                    "path IDs must be nonzero/unique and peers unique with valid ports",
                ));
            }
        }
        Ok(())
    }

    /// Non-loopback peers are activation-eligible now that remote relay
    /// traffic requires an authenticated X25519 handshake. Unicast endpoints
    /// with valid ports only; unspecified/multicast/broadcast are rejected.
    pub fn validate_activation(&self) -> Result<()> {
        if self.paths.is_empty() {
            return Err(EngineError::invalid("relay profile has no paths"));
        }
        for path in &self.paths {
            let peer = path.peer;
            if peer.port() == 0
                || peer.ip().is_unspecified()
                || peer.ip().is_multicast()
                || matches!(peer.ip(), std::net::IpAddr::V4(v4) if v4.is_broadcast())
            {
                return Err(EngineError::invalid(
                    "relay peer must be a specified unicast endpoint with a valid port",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GameIntegrationProfile {
    pub unique_id: String,
    pub executable_identity: String,
    pub integration: IntegrationKind,
    pub local_bind: Option<SocketAddr>,
    pub destination: Option<SocketAddr>,
    pub relay_profile: Option<String>,
    pub mode: NetworkMode,
    pub max_paths: usize,
    pub enabled: bool,
}

impl Default for GameIntegrationProfile {
    fn default() -> Self {
        Self {
            unique_id: String::new(),
            executable_identity: String::new(),
            integration: IntegrationKind::Unsupported,
            local_bind: None,
            destination: None,
            relay_profile: None,
            mode: NetworkMode::Direct,
            max_paths: 1,
            enabled: false,
        }
    }
}

impl GameIntegrationProfile {
    pub fn validate(&self, config: &EngineConfig) -> Result<()> {
        if self.unique_id.trim().is_empty()
            || self.unique_id.len() > 256
            || self.max_paths > config.limits.max_paths
        {
            return Err(EngineError::invalid(
                "game unique ID or path cap is invalid",
            ));
        }
        if self.integration == IntegrationKind::Unsupported {
            return (!self.enabled)
                .then_some(())
                .ok_or_else(|| EngineError::invalid("an unsupported game cannot be enabled"));
        }
        if !valid_exe(&self.executable_identity) || !self.enabled {
            return Err(EngineError::invalid(
                "supported integrations require an .exe identity and explicit enablement",
            ));
        }
        match self.integration {
            IntegrationKind::DirectUdp | IntegrationKind::CustomRelay => {
                let bind = self
                    .local_bind
                    .ok_or_else(|| EngineError::invalid("local relay bind is required"))?;
                let destination = self
                    .destination
                    .ok_or_else(|| EngineError::invalid("destination is required"))?;
                validate_relay_endpoints(bind, destination)?;
            }
            IntegrationKind::Socks5Udp
            | IntegrationKind::RouteOnly
            | IntegrationKind::Unsupported => {}
        }
        if self.integration == IntegrationKind::CustomRelay {
            let name = self.relay_profile.as_deref().unwrap_or("");
            let profile = config
                .profiles
                .iter()
                .find(|item| item.name == name)
                .ok_or_else(|| EngineError::invalid("referenced relay profile does not exist"))?;
            profile.validate(&config.limits)?;
        }
        Ok(())
    }
}

fn valid_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid_exe(value: &str) -> bool {
    value.len() <= 255
        && value.to_ascii_lowercase().ends_with(".exe")
        && !value
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
}
