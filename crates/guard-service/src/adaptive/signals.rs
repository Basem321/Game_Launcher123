//! Pure signal types shared by the telemetry sampler and the adaptive controller.

use radial_core::guard::ProtectedContext;
use std::collections::VecDeque;

/// One RTT observation set. Missing probes stay `None`; they are never zeroed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RttSample {
    pub gateway_ms: Option<f64>,
    pub internet_ms: Option<f64>,
    pub game_ms: Option<f64>,
}

/// One process network observation with identity and exclusion context.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcessSample {
    pub pid: u32,
    pub exe: String,
    /// Total outbound bytes per second (TCP + UDP).
    pub tx_bps: u64,
    /// Total inbound bytes per second (TCP + UDP).
    pub rx_bps: u64,
    pub tx_udp_bps: u64,
    pub rx_udp_bps: u64,
    /// Process creation FILETIME; required before any action.
    pub start_time: Option<u64>,
    /// Full image path; required before any action.
    pub full_path: Option<String>,
    pub is_foreground: bool,
    pub has_audio: bool,
    pub is_service: bool,
    pub in_active_session: bool,
    pub is_browser: bool,
    /// Proved via WMI/NtQueryInformationProcess command line.
    pub browser_network_service: bool,
}

impl ProcessSample {
    pub fn tcp_tx_bps(&self) -> u64 {
        self.tx_bps.saturating_sub(self.tx_udp_bps)
    }

    pub fn tcp_rx_bps(&self) -> u64 {
        self.rx_bps.saturating_sub(self.rx_udp_bps)
    }
}

impl SessionSignals {
    /// Launcher TCP bytes per second. Used both for diagnostics and for the
    /// TCP-only launcher candidate; UDP game traffic is excluded.
    pub fn launcher_tcp_total_bps(&self) -> u64 {
        let Some(launcher) = self.launcher_exe.as_deref() else {
            return 0;
        };
        self.processes
            .iter()
            .filter(|sample| sample.exe.eq_ignore_ascii_case(launcher))
            .map(|sample| sample.tcp_tx_bps().saturating_add(sample.tcp_rx_bps()))
            .fold(0u64, u64::saturating_add)
    }
}

/// Full per-tick input to the controller.
#[derive(Debug, Clone)]
pub struct SessionSignals {
    pub gateway_ms: Option<f64>,
    pub internet_ms: Option<f64>,
    pub game_ms: Option<f64>,
    /// Median of the last [`crate::adaptive::constants::RTT_MEDIAN_WINDOW`] samples.
    pub internet_median_ms: Option<f64>,
    pub gateway_median_ms: Option<f64>,
    pub tunnel_detected: bool,
    /// A default-route change was observed during this session (diagnostic only).
    pub route_changed: bool,
    /// DNS servers are configured; the controller never changes them.
    pub dns_present: bool,
    pub on_ac_power: bool,
    pub active_interface: Option<String>,
    pub game_exe: Option<String>,
    pub launcher_exe: Option<String>,
    pub session_started_unix_ms: u64,
    pub protected: ProtectedContext,
    pub processes: Vec<ProcessSample>,
    /// BUG-010: false when no fresh agent report exists, meaning
    /// foreground/audio flags are UNKNOWN (not "absent"). Exclusions
    /// then allow throttling but never suspension. Defaults to true so
    /// hand-built signals keep their previous meaning; the sampler sets
    /// it explicitly from report freshness every tick.
    pub session_context_known: bool,
}

impl Default for SessionSignals {
    fn default() -> Self {
        Self {
            gateway_ms: None,
            internet_ms: None,
            game_ms: None,
            internet_median_ms: None,
            gateway_median_ms: None,
            tunnel_detected: false,
            route_changed: false,
            dns_present: false,
            on_ac_power: false,
            active_interface: None,
            game_exe: None,
            launcher_exe: None,
            session_started_unix_ms: 0,
            protected: ProtectedContext::default(),
            processes: Vec::new(),
            session_context_known: true,
        }
    }
}

/// Fixed-size rolling window used for medians (last N samples).
#[derive(Debug, Clone, Default)]
pub struct MedianWindow {
    capacity: usize,
    values: VecDeque<f64>,
}

impl MedianWindow {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            values: VecDeque::new(),
        }
    }

    pub fn push(&mut self, value: f64) {
        if !value.is_finite() || value < 0.0 {
            return;
        }
        if self.values.len() == self.capacity {
            self.values.pop_front();
        }
        self.values.push_back(value);
    }

    pub fn median(&self) -> Option<f64> {
        median(self.values.iter().copied().collect::<Vec<_>>().as_slice())
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn clear(&mut self) {
        self.values.clear();
    }
}

/// Median of a slice, ignoring nothing (callers filter non-finite values).
pub fn median(values: &[f64]) -> Option<f64> {
    let mut finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return None;
    }
    finite.sort_by(f64::total_cmp);
    let mid = finite.len() / 2;
    if finite.len() % 2 == 1 {
        Some(finite[mid])
    } else {
        Some((finite[mid - 1] + finite[mid]) / 2.0)
    }
}

/// Converts a Windows FILETIME (100 ns ticks since 1601) to Unix milliseconds.
pub fn filetime_to_unix_ms(filetime: u64) -> u64 {
    const EPOCH_DIFF_MS: u64 = 11_644_473_600_000;
    filetime
        .saturating_div(10_000)
        .saturating_sub(EPOCH_DIFF_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_handles_odd_even_and_empty_inputs() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[5.0]), Some(5.0));
        assert_eq!(median(&[9.0, 1.0, 5.0]), Some(5.0));
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.5));
    }

    #[test]
    fn rolling_window_keeps_only_the_configured_capacity() {
        let mut window = MedianWindow::new(5);
        for value in [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0] {
            window.push(value);
        }
        assert_eq!(window.len(), 5);
        assert_eq!(window.median(), Some(50.0));
        window.clear();
        assert_eq!(window.median(), None);
    }

    #[test]
    fn filetime_conversion_matches_known_epoch() {
        // 2024-01-01T00:00:00Z in FILETIME ticks.
        assert_eq!(
            filetime_to_unix_ms(133_485_408_000_000_000),
            1_704_067_200_000
        );
    }
}
