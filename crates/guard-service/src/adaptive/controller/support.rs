//! Decision log and status snapshot synchronization.

use super::AdaptiveController;
use crate::adaptive::report::{AdaptiveActionReport, AdaptiveDecision};

/// Ping/byte measurements attached to one decision-log entry.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct DecisionMetrics {
    pub before_ms: Option<f64>,
    pub after_ms: Option<f64>,
    pub bytes_bps: u64,
}

impl AdaptiveController {
    pub(super) fn decision(
        &mut self,
        at: &str,
        exe: &str,
        action: &str,
        metrics: DecisionMetrics,
        reason: &str,
    ) {
        self.report.decisions.push(AdaptiveDecision {
            at: at.into(),
            exe: exe.into(),
            action: action.into(),
            ping_before_ms: metrics.before_ms,
            ping_after_ms: metrics.after_ms,
            bytes_bps: metrics.bytes_bps,
            reason: reason.into(),
        });
        if self.report.decisions.len() > 50 {
            self.report.decisions.remove(0);
        }
    }

    pub(super) fn sync_report(&mut self) {
        self.report.actions = self
            .actions
            .iter()
            .map(|action| AdaptiveActionReport {
                id: action.id.clone(),
                exe: action.exe.clone(),
                kind: action.kind.into(),
                ping_before_ms: action.ping_before,
                ping_after_ms: action.ping_after,
                bytes_bps: action.bytes_bps,
                reason: action.reason.clone(),
                active: action.applied,
            })
            .collect();
    }
}
