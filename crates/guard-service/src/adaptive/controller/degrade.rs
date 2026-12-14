//! Degradation handling and causal-experiment startup.

use super::support::DecisionMetrics;
use super::{ActionIdentity, ActiveAction, AdaptiveCommand, AdaptiveController};
use crate::adaptive::candidates::{self, Candidate};
use crate::adaptive::constants::{
    DEGRADE_TIMEOUT_MS, DSCP_OFFENDER, MAX_ACTIVE_ACTIONS, MAX_CANDIDATES_PER_INCIDENT,
    OFFENDER_THROTTLE_KBPS, RESTORE_HYSTERESIS_MS, RESTORE_STABLE_MS,
};
use crate::adaptive::experiment::{Experiment, ExperimentSubject};
use crate::adaptive::signals::SessionSignals;
use crate::adaptive::tuning::{self, TuningCandidate};

impl AdaptiveController {
    pub(super) fn on_normal_rtt(
        &mut self,
        current: f64,
        signals: &SessionSignals,
        now_ms: u64,
        now_unix_s: u64,
        now_utc: &str,
        out: &mut Vec<AdaptiveCommand>,
    ) {
        if self.actions.is_empty() {
            self.quiet_samples = self.quiet_samples.saturating_add(1);
            self.quiet_window.push(current);
            self.report.external_cause = None;
            self.degraded_since_ms = None;
            // BUG-013: the per-incident candidate budget resets after a
            // sustained quiet spell; previously `tried` only grew, so
            // the controller permanently stood down after 3 experiments
            // in a session and misreported later incidents as external.
            let quiet_for = self
                .quiet_since_ms
                .map(|since| now_ms.saturating_sub(since))
                .unwrap_or(0);
            if quiet_for >= RESTORE_STABLE_MS {
                self.tried.clear();
            }
            self.quiet_since_ms.get_or_insert(now_ms);
            return;
        }
        self.quiet_since_ms = None;
        if !candidates::rank(signals, &self.memory, now_unix_s).is_empty() {
            self.restore_since_ms = None;
            return;
        }
        let since = *self.restore_since_ms.get_or_insert(now_ms);
        let stable = if self.restore_backoff {
            RESTORE_STABLE_MS * 2
        } else {
            RESTORE_STABLE_MS
        };
        if now_ms.saturating_sub(since) < stable {
            return;
        }
        if let Some(action) = self.actions.pop() {
            out.push(AdaptiveCommand::Restore {
                action_id: action.id.clone(),
            });
            self.decision(
                now_utc,
                &action.exe,
                "restore",
                DecisionMetrics {
                    before_ms: action.ping_before,
                    after_ms: Some(current),
                    bytes_bps: action.bytes_bps,
                },
                "RTT normal and no candidate over the byte floor; gradual restore",
            );
            self.last_restore_ms = Some(now_ms);
        }
        self.restore_since_ms = None;
    }

    pub(super) fn on_degraded_rtt(
        &mut self,
        current: f64,
        signals: &SessionSignals,
        now_ms: u64,
        now_unix_s: u64,
        now_utc: &str,
        out: &mut Vec<AdaptiveCommand>,
    ) {
        self.restore_since_ms = None;
        self.quiet_since_ms = None;
        let since = *self.degraded_since_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) < DEGRADE_TIMEOUT_MS {
            return;
        }
        if self
            .last_restore_ms
            .is_some_and(|at| now_ms.saturating_sub(at) <= RESTORE_HYSTERESIS_MS)
        {
            self.restore_backoff = true;
        }
        if now_ms < self.cooldown_until_ms {
            return;
        }
        if self.actions.len() >= MAX_ACTIVE_ACTIONS {
            return;
        }
        if self.tried.len() >= MAX_CANDIDATES_PER_INCIDENT {
            self.report.external_cause =
                Some("No local offender improved RTT; likely external (ISP/router)".into());
            return;
        }
        let ranked = candidates::rank(signals, &self.memory, now_unix_s);
        if ranked.is_empty() {
            // Sustained degradation with nothing local to blame: every process
            // is either under the byte floor or excluded. Record the cause so
            // the panel can explain the silence; never invent an offender.
            self.report.external_cause = Some(
                "RTT degraded with no eligible local offender; likely external (ISP/router or Wi-Fi)"
                    .into(),
            );
            return;
        }
        let candidate = ranked.into_iter().find(|candidate| {
            !self.tried.contains(&candidate.key())
                && !self
                    .actions
                    .iter()
                    .any(|action| action.exe.eq_ignore_ascii_case(&candidate.exe))
        });
        if let Some(candidate) = candidate {
            out.extend(self.start_experiment(candidate, current, now_ms, now_utc));
        }
    }

    pub(super) fn start_experiment(
        &mut self,
        candidate: Candidate,
        before: f64,
        now_ms: u64,
        now_utc: &str,
    ) -> Vec<AdaptiveCommand> {
        self.tried.push(candidate.key());
        self.stage_window.clear();
        self.next_seq += 1;
        let action_id = format!("adaptive-{}", self.next_seq);
        self.experiment = Some(Experiment::start(
            ExperimentSubject {
                key: candidate.key(),
                pid: candidate.pid,
                exe: candidate.exe.clone(),
                full_path: candidate.full_path.clone(),
                start_time: candidate.start_time,
                load: candidate.load,
                suspend_allowed: candidate.suspend_allowed,
            },
            action_id.clone(),
            before,
            now_ms,
        ));
        let bytes = candidate.tx_bps.saturating_add(candidate.rx_bps);
        let identity = ActionIdentity {
            pid: candidate.pid,
            start_time: candidate.start_time,
            path: candidate.full_path.clone(),
        };
        self.actions.push(ActiveAction {
            id: action_id.clone(),
            exe: candidate.exe.clone(),
            path: candidate.full_path.clone(),
            kind: "throttle",
            experiment_id: Some(action_id.clone()),
            ping_before: Some(before),
            ping_after: None,
            bytes_bps: bytes,
            reason: "RTT degraded; stage 1 upload throttle".into(),
            applied: false,
        });
        let mut out = vec![AdaptiveCommand::Throttle {
            action_id: action_id.clone(),
            exe: candidate.exe.clone(),
            kbps: OFFENDER_THROTTLE_KBPS,
            identity: Some(identity.clone()),
            tcp_only: candidate.tcp_only,
        }];
        if tuning::allowed(&self.gate, TuningCandidate::DscpOffender) {
            let dscp_id = format!("{action_id}-dscp");
            self.actions.push(ActiveAction {
                id: dscp_id.clone(),
                exe: candidate.exe.clone(),
                path: candidate.full_path,
                kind: "dscp",
                experiment_id: Some(action_id),
                ping_before: Some(before),
                ping_after: None,
                bytes_bps: bytes,
                reason: "RTT degraded; gated DSCP 8 marking".into(),
                applied: false,
            });
            out.push(AdaptiveCommand::Dscp {
                action_id: dscp_id,
                exe: candidate.exe.clone(),
                dscp: DSCP_OFFENDER,
                identity: Some(identity),
            });
        }
        self.decision(
            now_utc,
            &candidate.exe,
            "throttle",
            DecisionMetrics {
                before_ms: Some(before),
                after_ms: None,
                bytes_bps: bytes,
            },
            "stage 1 applied; measuring fixed window",
        );
        out
    }
}
