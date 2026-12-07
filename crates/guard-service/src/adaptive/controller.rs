//! Adaptive controller: ranks candidates, runs one causal experiment at a
//! time, keeps only measured wins, and gradually restores when RTT is normal.
//! The engine executes returned commands and journals them before actuation.
//!
//! The state machine is split across small child modules:
//! `degrade` (degradation/restore), `experiment` (causal evaluation),
//! `tuning` (measurement-gated candidates), and `support` (decision log).

use super::baseline::{self, Baseline};
use super::constants::{BASELINE_QUIET_MS, DEGRADE_THRESHOLD_MS};
use super::experiment::Experiment;
use super::memory::AdaptiveMemory;
use super::report::AdaptiveReport;
use super::signals::{MedianWindow, RttSample, SessionSignals};
use super::tuning::TuningGate;

mod degrade;
mod experiment;
mod support;
mod tuning;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionIdentity {
    pub pid: u32,
    pub start_time: u64,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdaptiveCommand {
    Throttle {
        action_id: String,
        exe: String,
        kbps: u32,
        identity: Option<ActionIdentity>,
        tcp_only: bool,
    },
    Dscp {
        action_id: String,
        exe: String,
        dscp: u8,
        identity: Option<ActionIdentity>,
    },
    Suspend {
        action_id: String,
        pid: u32,
        exe: String,
        start_time: u64,
    },
    Restore {
        action_id: String,
    },
    TuningTcpAck {
        action_id: String,
        interface: String,
        value: u32,
    },
    TuningCoreParking {
        action_id: String,
        value: u32,
    },
}

impl AdaptiveCommand {
    pub fn action_id(&self) -> &str {
        match self {
            Self::Throttle { action_id, .. }
            | Self::Dscp { action_id, .. }
            | Self::Suspend { action_id, .. }
            | Self::Restore { action_id }
            | Self::TuningTcpAck { action_id, .. }
            | Self::TuningCoreParking { action_id, .. } => action_id,
        }
    }
}

#[derive(Debug, Clone)]
struct ActiveAction {
    id: String,
    exe: String,
    path: String,
    kind: &'static str,
    experiment_id: Option<String>,
    ping_before: Option<f64>,
    ping_after: Option<f64>,
    bytes_bps: u64,
    reason: String,
    applied: bool,
}

pub struct AdaptiveController {
    memory: AdaptiveMemory,
    gate: TuningGate,
    baseline: Option<Baseline>,
    rtt_window: MedianWindow,
    stage_window: MedianWindow,
    quiet_window: MedianWindow,
    experiment: Option<Experiment>,
    actions: Vec<ActiveAction>,
    tried: Vec<String>,
    cooldown_until_ms: u64,
    restore_since_ms: Option<u64>,
    last_restore_ms: Option<u64>,
    restore_backoff: bool,
    degraded_since_ms: Option<u64>,
    quiet_since_ms: Option<u64>,
    next_seq: u64,
    tunings_emitted: bool,
    quiet_samples: u32,
    report: AdaptiveReport,
}

impl AdaptiveController {
    pub fn new(memory: AdaptiveMemory, gate: TuningGate, baseline: Option<Baseline>) -> Self {
        let baseline_note = baseline.as_ref().map_or_else(
            || "unavailable".to_string(),
            |b| format!("{:.0} ms", b.internet_ms),
        );
        Self {
            memory,
            gate,
            baseline,
            rtt_window: MedianWindow::new(5),
            stage_window: MedianWindow::new(10),
            quiet_window: MedianWindow::new(60),
            experiment: None,
            actions: Vec::new(),
            tried: Vec::new(),
            cooldown_until_ms: 0,
            restore_since_ms: None,
            last_restore_ms: None,
            restore_backoff: false,
            degraded_since_ms: None,
            quiet_since_ms: None,
            next_seq: 0,
            tunings_emitted: false,
            quiet_samples: 0,
            report: AdaptiveReport {
                active: true,
                note: Some(format!("session baseline {baseline_note}")),
                ..Default::default()
            },
        }
    }

    #[cfg(test)]
    pub fn memory(&self) -> &AdaptiveMemory {
        &self.memory
    }

    pub fn report(&self) -> AdaptiveReport {
        self.report.clone()
    }

    /// One watchdog tick. Commands must be journaled and applied by the engine
    /// before the next tick; results feed back through `on_result`.
    pub fn tick(
        &mut self,
        signals: &SessionSignals,
        now_ms: u64,
        now_unix_s: u64,
        now_utc: &str,
    ) -> Vec<AdaptiveCommand> {
        self.report.active = true;
        self.report.current_ms = signals.internet_median_ms.or(signals.internet_ms);
        self.report.gateway_ms = signals.gateway_median_ms.or(signals.gateway_ms);
        self.report.game_ms = signals.game_ms;
        self.report.baseline_ms = self.baseline.as_ref().map(|b| b.internet_ms);
        let launcher_tcp = signals.launcher_tcp_total_bps();
        if launcher_tcp > 0 {
            self.report.note = Some(format!(
                "launcher TCP {} kbps observed (diagnostic only)",
                launcher_tcp / 1_000
            ));
        }
        if signals.route_changed {
            self.report.note =
                Some("default route changed during this session (diagnostic only)".into());
        } else if !signals.dns_present {
            self.report.note =
                Some("no DNS servers detected on the active adapter (diagnostic only)".into());
        }
        let mut out = self.maybe_gate_tunings(signals);
        if let Some(ms) = signals.internet_median_ms {
            self.rtt_window.push(ms);
        }
        if signals.tunnel_detected {
            self.report.external_cause =
                Some("VPN/tunnel adapter active; adaptive Guard stands down".into());
            self.sync_report();
            return out;
        }
        let Some(baseline_ms) = self.baseline.as_ref().map(|b| b.internet_ms) else {
            // A first session cannot compare against a baseline, but it must
            // still accumulate the quiet window so `finish_session` can export
            // one for the next session.
            if let Some(current) = signals.internet_median_ms {
                self.on_normal_rtt(current, signals, now_ms, now_unix_s, now_utc, &mut out);
            }
            self.report.note = Some("No trusted baseline yet; measuring only".into());
            self.sync_report();
            return out;
        };
        let current = self.rtt_window.median();
        if self.experiment.is_some() {
            out.extend(self.evaluate_experiment(
                current,
                baseline_ms,
                signals,
                now_ms,
                now_unix_s,
                now_utc,
            ));
            self.sync_report();
            return out;
        }
        let Some(current) = current else {
            self.sync_report();
            return out;
        };
        if current <= baseline_ms + DEGRADE_THRESHOLD_MS {
            self.on_normal_rtt(current, signals, now_ms, now_unix_s, now_utc, &mut out);
        } else {
            self.on_degraded_rtt(current, signals, now_ms, now_unix_s, now_utc, &mut out);
        }
        self.sync_report();
        out
    }

    /// Exports a new baseline only after a quiet, measured session.
    pub fn finish_session(&mut self, now_ms: u64, now_unix_s: u64) -> Option<Baseline> {
        if !self.actions.is_empty() {
            return None;
        }
        let quiet = self
            .quiet_since_ms
            .is_some_and(|since| now_ms.saturating_sub(since) >= BASELINE_QUIET_MS);
        if !quiet {
            return None;
        }
        baseline::from_quiet_session(
            RttSample {
                internet_ms: self.quiet_window.median(),
                gateway_ms: self.report.gateway_ms,
                game_ms: self.report.game_ms,
            },
            self.quiet_samples,
            now_unix_s,
        )
    }

    /// Persists memory after the session ends (never during gameplay).
    pub fn save_memory(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        self.memory.save(path)
    }
}

#[cfg(test)]
#[path = "controller_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "controller_bootstrap_tests.rs"]
mod bootstrap_tests;

#[cfg(test)]
#[path = "controller_degrade_tests.rs"]
mod degrade_tests;
