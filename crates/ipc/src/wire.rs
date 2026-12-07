//! Shared wire payloads for metrics and adaptive status.

use serde::{Deserialize, Serialize};

/// Per-process network rate snapshot carried inside `Response::Metrics`.
/// The 3 s / 10 s rates and UDP split are additive and default to zero so
/// older clients keep parsing the payload.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProcessBps {
    pub pid: u32,
    pub exe: String,
    pub rx_bps: u64,
    pub tx_bps: u64,
    #[serde(default)]
    pub rx_udp_bps: u64,
    #[serde(default)]
    pub tx_udp_bps: u64,
    #[serde(default)]
    pub rx_3s_bps: u64,
    #[serde(default)]
    pub tx_3s_bps: u64,
    #[serde(default)]
    pub rx_10s_bps: u64,
    #[serde(default)]
    pub tx_10s_bps: u64,
}

/// Additive adaptive status shown in the Guard panel.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveReport {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub baseline_ms: Option<f64>,
    #[serde(default)]
    pub current_ms: Option<f64>,
    #[serde(default)]
    pub gateway_ms: Option<f64>,
    #[serde(default)]
    pub game_ms: Option<f64>,
    #[serde(default)]
    pub actions: Vec<AdaptiveActionReport>,
    #[serde(default)]
    pub decisions: Vec<AdaptiveDecision>,
    #[serde(default)]
    pub external_cause: Option<String>,
    #[serde(default)]
    pub tunings: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveActionReport {
    pub id: String,
    pub exe: String,
    pub kind: String,
    #[serde(default)]
    pub ping_before_ms: Option<f64>,
    #[serde(default)]
    pub ping_after_ms: Option<f64>,
    #[serde(default)]
    pub bytes_bps: u64,
    pub reason: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveDecision {
    pub at: String,
    pub exe: String,
    pub action: String,
    #[serde(default)]
    pub ping_before_ms: Option<f64>,
    #[serde(default)]
    pub ping_after_ms: Option<f64>,
    #[serde(default)]
    pub bytes_bps: u64,
    pub reason: String,
}
