//! Honest per-game integration capability reporting; UDP use is not evidence.

use crate::config::{GameIntegrationProfile, IntegrationKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationSupport {
    ConfigurableServer,
    OfficialProxy,
    Socks5Udp,
    LocalUdpRelay,
    ExternalRelay,
    RouteOnly,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityReport {
    pub unique_id: String,
    pub support: IntegrationSupport,
    pub supported: bool,
    pub live_available: bool,
    pub simulation_only: bool,
    pub reason: String,
}

impl CapabilityReport {
    pub fn from_profile(profile: &GameIntegrationProfile) -> Self {
        let (support, live, simulation, reason) = match profile.integration {
            IntegrationKind::Unsupported => (
                IntegrationSupport::Unsupported,
                false,
                false,
                "no documented compatible endpoint or proxy integration is configured",
            ),
            IntegrationKind::DirectUdp => (
                IntegrationSupport::LocalUdpRelay,
                true,
                false,
                "explicit local UDP relay configuration; the application must send to the loopback listener",
            ),
            IntegrationKind::Socks5Udp => (
                IntegrationSupport::Socks5Udp,
                true,
                false,
                "available only when the application itself supports SOCKS5 UDP ASSOCIATE",
            ),
            IntegrationKind::CustomRelay => (
                IntegrationSupport::ExternalRelay,
                false,
                true,
                "custom remote activation is disabled; authenticated loopback simulation only",
            ),
            IntegrationKind::RouteOnly => (
                IntegrationSupport::RouteOnly,
                true,
                false,
                "route-only is not multipath; mutation requires a host-route preview, confirmation, and elevation",
            ),
        };
        Self {
            unique_id: profile.unique_id.clone(),
            support,
            supported: profile.integration != IntegrationKind::Unsupported,
            live_available: live && profile.enabled,
            simulation_only: simulation,
            reason: reason.into(),
        }
    }

    pub fn unsupported(unique_id: impl Into<String>) -> Self {
        Self {
            unique_id: unique_id.into(),
            support: IntegrationSupport::Unsupported,
            supported: false,
            live_available: false,
            simulation_only: false,
            reason: "no supported network configuration mechanism is recorded".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_profile_is_never_inferred_compatible() {
        let report = CapabilityReport::unsupported("neutral-id");
        assert!(!report.supported);
        assert!(!report.live_available);
    }
}
