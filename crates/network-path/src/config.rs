//! Versioned non-secret configuration and conservative resource limits.

use crate::error::{EngineError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};

mod limits;
mod profiles;

pub use limits::ResourceLimits;
pub use profiles::{GameIntegrationProfile, PathConfig, RelayProfile};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_DATAGRAM: usize = 1400;
pub const DEFAULT_PAYLOAD: usize = 1200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchedulingPolicy {
    SingleBest,
    ControlledDuplication,
    Adaptive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationKind {
    Unsupported,
    DirectUdp,
    Socks5Udp,
    CustomRelay,
    RouteOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkMode {
    Direct,
    Socks5,
    Tunnel,
    RouteOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    pub schema_version: u32,
    pub enabled: bool,
    pub limits: ResourceLimits,
    pub profiles: Vec<RelayProfile>,
    pub games: Vec<GameIntegrationProfile>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            enabled: false,
            limits: ResourceLimits::default(),
            profiles: Vec::new(),
            games: Vec::new(),
        }
    }
}

impl EngineConfig {
    pub fn from_json(input: &str) -> Result<Self> {
        if input.len() > 1024 * 1024 {
            return Err(EngineError::invalid(
                "network path configuration exceeds 1 MiB",
            ));
        }
        let config: Self = serde_json::from_str(input).map_err(|error| {
            EngineError::new(
                "InvalidConfiguration",
                format!("configuration JSON is invalid: {error}"),
            )
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn to_json_pretty(&self) -> Result<String> {
        self.validate()?;
        serde_json::to_string_pretty(self)
            .map_err(|error| EngineError::new("ConfigurationSerialization", error.to_string()))
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != SCHEMA_VERSION
            || self.profiles.len() > 16
            || self.games.len() > 512
        {
            return Err(EngineError::invalid(
                "unsupported schema or too many profiles/games",
            ));
        }
        self.limits.validate()?;
        let mut names = HashSet::new();
        let mut games = HashSet::new();
        for profile in &self.profiles {
            profile.validate(&self.limits)?;
            if !names.insert(profile.name.as_str()) {
                return Err(EngineError::invalid("relay profile names must be unique"));
            }
        }
        for game in &self.games {
            game.validate(self)?;
            if !games.insert(game.unique_id.as_str()) {
                return Err(EngineError::invalid("game integration IDs must be unique"));
            }
        }
        Ok(())
    }
}

pub fn validate_relay_endpoints(bind: SocketAddr, destination: SocketAddr) -> Result<()> {
    if !bind.ip().is_loopback()
        || bind.port() == 0
        || destination.port() == 0
        || bind == destination
    {
        return Err(EngineError::invalid(
            "relay requires a nonzero loopback listener, valid destination, and no packet loop",
        ));
    }
    if destination.ip().is_multicast() || destination.ip().is_unspecified() {
        return Err(EngineError::invalid(
            "destination must be a unicast address",
        ));
    }
    Ok(())
}

pub fn loopback_for(ip: IpAddr) -> SocketAddr {
    SocketAddr::new(
        if ip.is_ipv4() {
            IpAddr::from([127, 0, 0, 1])
        } else {
            IpAddr::from([0u16, 0, 0, 0, 0, 0, 0, 1])
        },
        0,
    )
}
