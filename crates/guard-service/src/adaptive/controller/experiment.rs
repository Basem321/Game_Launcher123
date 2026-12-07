//! Causal-experiment evaluation, abort, and user-triggered restoration.

use super::support::DecisionMetrics;
use super::{ActiveAction, AdaptiveCommand, AdaptiveController};
use crate::adaptive::constants::{
    EXPERIMENT_COOLDOWN_MS, MAX_CANDIDATES_PER_INCIDENT, MEASURE_WINDOW_MS,
};
use crate::adaptive::experiment::{Evaluation, Experiment};
use crate::adaptive::signals::SessionSignals;

impl AdaptiveController {
    pub(super) fn evaluate_experiment(
        &mut self,
        current: Option<f64>,
        baseline_ms: f64,
        signals: &SessionSignals,
        now_ms: u64,
        now_unix_s: u64,
        now_utc: &str,
    ) -> Vec<AdaptiveCommand> {
        let Some(experiment) = self.experiment.clone() else {
            return Vec::new();
        };
        if let Some(ms) = current {
            self.stage_window.push(ms);
        }
        if !experiment.due(now_ms) {
            return Vec::new();
        }
        let overdue = now_ms.saturating_sub(experiment.applied_at_ms) >= MEASURE_WINDOW_MS * 3;
        let Some(after) = self.stage_window.median().or(current) else {
            return if overdue {
                self.abort(
                    &experiment,
                    "no RTT samples during measurement window",
                    false,
                    now_ms,
                    now_unix_s,
                    now_utc,
                )
            } else {
                Vec::new()
            };
        };
        if self.stage_window.len() < 3 && !overdue {
            return Vec::new();
        }
        match experiment.evaluate(after, baseline_ms) {
            Evaluation::Guilty | Evaluation::ImprovedNotNear => {
                let near = experiment.evaluate(after, baseline_ms) == Evaluation::Guilty;
                for action in self.actions.iter_mut().filter(|action| {
                    action.experiment_id.as_deref() == Some(experiment.action_id.as_str())
                }) {
                    action.ping_after = Some(after);
                    action.reason = if near {
                        "RTT improved near baseline; kept".into()
                    } else {
                        "RTT improved but still above baseline; kept".into()
                    };
                }
                self.memory
                    .record_conviction(&experiment.exe, &experiment.full_path, now_unix_s);
                self.decision(
                    now_utc,
                    &experiment.exe,
                    "keep",
                    DecisionMetrics {
                        before_ms: Some(experiment.before_ms),
                        after_ms: Some(after),
                        bytes_bps: self.experiment_bytes(&experiment.action_id),
                    },
                    if near {
                        "causal improvement confirmed; action kept"
                    } else {
                        "partial causal improvement confirmed; action kept"
                    },
                );
                self.experiment = None;
                self.stage_window.clear();
                self.cooldown_until_ms = now_ms.saturating_add(EXPERIMENT_COOLDOWN_MS);
                Vec::new()
            }
            Evaluation::TrySuspend => {
                let still_running = signals.processes.iter().any(|process| {
                    process.pid == experiment.pid
                        && process.start_time == Some(experiment.start_time)
                });
                if still_running {
                    let suspend_id = format!("{}-suspend", experiment.action_id);
                    let bytes = self.experiment_bytes(&experiment.action_id);
                    self.actions.push(ActiveAction {
                        id: suspend_id.clone(),
                        exe: experiment.exe.clone(),
                        path: experiment.full_path.clone(),
                        kind: "suspend",
                        experiment_id: Some(experiment.action_id.clone()),
                        ping_before: Some(experiment.before_ms),
                        ping_after: None,
                        bytes_bps: bytes,
                        reason: "throttle did not restore RTT; stage 2 temporary suspension".into(),
                        applied: false,
                    });
                    if let Some(active) = self.experiment.as_mut() {
                        active.advance_to_suspend(now_ms);
                    }
                    self.stage_window.clear();
                    self.decision(
                        now_utc,
                        &experiment.exe,
                        "suspend",
                        DecisionMetrics {
                            before_ms: Some(experiment.before_ms),
                            after_ms: Some(after),
                            bytes_bps: bytes,
                        },
                        "throttle did not improve RTT; temporary suspension stage",
                    );
                    return vec![AdaptiveCommand::Suspend {
                        action_id: suspend_id,
                        pid: experiment.pid,
                        exe: experiment.exe,
                        start_time: experiment.start_time,
                    }];
                }
                self.abort(
                    &experiment,
                    "candidate exited before suspension; restored and marked innocent",
                    true,
                    now_ms,
                    now_unix_s,
                    now_utc,
                )
            }
            Evaluation::Innocent => self.abort(
                &experiment,
                "no measured RTT improvement; restored and marked innocent",
                true,
                now_ms,
                now_unix_s,
                now_utc,
            ),
            Evaluation::Waiting => Vec::new(),
        }
    }

    pub(super) fn experiment_bytes(&self, experiment_id: &str) -> u64 {
        self.actions
            .iter()
            .find(|action| action.experiment_id.as_deref() == Some(experiment_id))
            .map_or(0, |action| action.bytes_bps)
    }

    pub(super) fn abort(
        &mut self,
        experiment: &Experiment,
        reason: &str,
        mark_innocent: bool,
        now_ms: u64,
        now_unix_s: u64,
        now_utc: &str,
    ) -> Vec<AdaptiveCommand> {
        let mut out = Vec::new();
        let bytes = self.experiment_bytes(&experiment.action_id);
        for action in self
            .actions
            .iter()
            .filter(|action| action.experiment_id.as_deref() == Some(experiment.action_id.as_str()))
        {
            out.push(AdaptiveCommand::Restore {
                action_id: action.id.clone(),
            });
        }
        self.actions.retain(|action| {
            action.experiment_id.as_deref() != Some(experiment.action_id.as_str())
        });
        if mark_innocent {
            self.memory
                .record_innocence(&experiment.exe, &experiment.full_path, now_unix_s);
        }
        self.decision(
            now_utc,
            &experiment.exe,
            "restore",
            DecisionMetrics {
                before_ms: Some(experiment.before_ms),
                after_ms: None,
                bytes_bps: bytes,
            },
            reason,
        );
        self.experiment = None;
        self.stage_window.clear();
        self.cooldown_until_ms = now_ms.saturating_add(EXPERIMENT_COOLDOWN_MS);
        if self.tried.len() >= MAX_CANDIDATES_PER_INCIDENT {
            self.report.external_cause =
                Some("No local offender improved RTT; likely external (ISP/router)".into());
        }
        out
    }

    /// Feeds actuator success/failure back into the state machine.
    pub fn on_result(
        &mut self,
        action_id: &str,
        ok: bool,
        now_ms: u64,
        now_unix_s: u64,
        now_utc: &str,
    ) -> Vec<AdaptiveCommand> {
        if ok {
            if let Some(action) = self
                .actions
                .iter_mut()
                .find(|action| action.id == action_id)
            {
                action.applied = true;
            }
            return Vec::new();
        }
        let Some(index) = self
            .actions
            .iter()
            .position(|action| action.id == action_id)
        else {
            return Vec::new();
        };
        let action = self.actions.remove(index);
        self.decision(
            now_utc,
            &action.exe,
            "apply_failed",
            DecisionMetrics {
                before_ms: action.ping_before,
                after_ms: None,
                bytes_bps: action.bytes_bps,
            },
            "actuator failed; restoring experiment",
        );
        match self.experiment.clone() {
            Some(experiment)
                if action.experiment_id.as_deref() == Some(experiment.action_id.as_str()) =>
            {
                self.abort(
                    &experiment,
                    "experiment aborted after actuator failure",
                    false,
                    now_ms,
                    now_unix_s,
                    now_utc,
                )
            }
            _ => Vec::new(),
        }
    }

    /// User pressed Restore (or Protect) for one reported action.
    pub fn on_user_restore(&mut self, action_id: &str, now_unix_s: u64, now_utc: &str) {
        let Some(action) = self
            .actions
            .iter()
            .find(|action| action.id == action_id)
            .cloned()
        else {
            return;
        };
        self.actions.retain(|candidate| candidate.id != action_id);
        if !action.path.is_empty() {
            self.memory
                .record_innocence(&action.exe, &action.path, now_unix_s);
        }
        self.decision(
            now_utc,
            &action.exe,
            "user_restore",
            DecisionMetrics {
                before_ms: action.ping_before,
                after_ms: None,
                bytes_bps: action.bytes_bps,
            },
            "user restored the action; marked innocent for this exe",
        );
        if let Some(experiment) = self.experiment.clone() {
            if action.experiment_id.as_deref() == Some(experiment.action_id.as_str()) {
                self.experiment = None;
            }
        }
        self.sync_report();
    }
}
