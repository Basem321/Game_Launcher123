//! Causal experiment state machine: measure `before`, apply one stage, wait a
//! fixed window, measure `after`, then keep or restore. Nothing is kept unless
//! RTT improved beyond the fractional threshold.

use super::constants::{IMPROVEMENT_RATIO, MEASURE_WINDOW_MS, NEAR_BASELINE_MARGIN_MS};
use super::ladder::{self, LoadDirection, Stage};

#[derive(Debug, Clone, PartialEq)]
pub struct Experiment {
    pub key: String,
    pub action_id: String,
    pub pid: u32,
    pub exe: String,
    pub full_path: String,
    pub start_time: u64,
    pub before_ms: f64,
    pub stage: Stage,
    pub applied_at_ms: u64,
    pub suspend_tried: bool,
    pub load: LoadDirection,
    /// False for launchers/browsers whose suspension is forbidden.
    pub suspend_allowed: bool,
}

/// Verified identity and load shape for a new experiment.
#[derive(Debug, Clone, PartialEq)]
pub struct ExperimentSubject {
    pub key: String,
    pub pid: u32,
    pub exe: String,
    pub full_path: String,
    pub start_time: u64,
    pub load: LoadDirection,
    pub suspend_allowed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evaluation {
    /// RTT improved and is near the saved baseline: keep the action.
    Guilty,
    /// RTT improved but the link is still above baseline: keep, partial win.
    ImprovedNotNear,
    /// Throttle did not help and the load is download-heavy: suspend briefly.
    TrySuspend,
    /// No measured improvement: restore immediately and mark innocent.
    Innocent,
    /// The measurement window is not complete yet.
    Waiting,
}

pub fn improved(before_ms: f64, after_ms: f64) -> bool {
    before_ms > 0.0 && after_ms <= before_ms * (1.0 - IMPROVEMENT_RATIO)
}

pub fn near_baseline(baseline_ms: f64, after_ms: f64) -> bool {
    after_ms <= baseline_ms + NEAR_BASELINE_MARGIN_MS
}

impl Experiment {
    pub fn start(
        subject: ExperimentSubject,
        action_id: String,
        before_ms: f64,
        now_ms: u64,
    ) -> Self {
        Self {
            key: subject.key,
            action_id,
            pid: subject.pid,
            exe: subject.exe,
            full_path: subject.full_path,
            start_time: subject.start_time,
            before_ms,
            stage: ladder::first_stage(),
            applied_at_ms: now_ms,
            suspend_tried: false,
            load: subject.load,
            suspend_allowed: subject.suspend_allowed,
        }
    }

    pub fn due(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.applied_at_ms) >= MEASURE_WINDOW_MS
    }

    pub fn advance_to_suspend(&mut self, now_ms: u64) {
        if let Some(stage) = ladder::next_stage(self.load) {
            self.stage = stage;
        }
        self.applied_at_ms = now_ms;
        self.suspend_tried = true;
    }

    /// Evaluates the stage once the window has elapsed and a median exists.
    pub fn evaluate(&self, after_ms: f64, baseline_ms: f64) -> Evaluation {
        if !after_ms.is_finite() || after_ms <= 0.0 {
            return Evaluation::Waiting;
        }
        if improved(self.before_ms, after_ms) {
            return if near_baseline(baseline_ms, after_ms) {
                Evaluation::Guilty
            } else {
                Evaluation::ImprovedNotNear
            };
        }
        if self.stage == Stage::Throttle
            && self.suspend_allowed
            && !self.suspend_tried
            && matches!(self.load, LoadDirection::Download | LoadDirection::Balanced)
        {
            Evaluation::TrySuspend
        } else {
            Evaluation::Innocent
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn experiment(load: LoadDirection) -> Experiment {
        Experiment::start(
            ExperimentSubject {
                key: "sync.exe|hash".into(),
                pid: 10,
                exe: "sync.exe".into(),
                full_path: r"C:\Apps\sync.exe".into(),
                start_time: 133_700_000_000_000_000,
                load,
                suspend_allowed: true,
            },
            "adaptive-1".into(),
            120.0,
            1_000,
        )
    }

    #[test]
    fn window_and_threshold_formulas_are_exact() {
        assert!(improved(100.0, 80.0));
        assert!(!improved(100.0, 80.1));
        assert!(!improved(0.0, 0.0));
        assert!(near_baseline(40.0, 55.0));
        assert!(!near_baseline(40.0, 55.1));
    }

    #[test]
    fn experiment_waits_for_the_fixed_measurement_window() {
        let e = experiment(LoadDirection::Upload);
        assert!(!e.due(1_000 + MEASURE_WINDOW_MS - 1));
        assert!(e.due(1_000 + MEASURE_WINDOW_MS));
    }

    #[test]
    fn improvement_near_baseline_is_guilty_and_partial_improvement_is_kept() {
        let e = experiment(LoadDirection::Upload);
        assert_eq!(e.evaluate(60.0, 50.0), Evaluation::Guilty);
        assert_eq!(e.evaluate(80.0, 50.0), Evaluation::ImprovedNotNear);
    }

    #[test]
    fn no_improvement_download_escalates_and_upload_does_not() {
        assert_eq!(
            experiment(LoadDirection::Download).evaluate(119.0, 50.0),
            Evaluation::TrySuspend
        );
        assert_eq!(
            experiment(LoadDirection::Upload).evaluate(119.0, 50.0),
            Evaluation::Innocent
        );

        let mut suspended = experiment(LoadDirection::Download);
        suspended.advance_to_suspend(2_000);
        assert_eq!(suspended.stage, Stage::Suspend);
        assert_eq!(suspended.evaluate(119.0, 50.0), Evaluation::Innocent);
    }

    #[test]
    fn suspension_forbidden_candidates_never_escalate() {
        let mut guarded = experiment(LoadDirection::Download);
        guarded.suspend_allowed = false;
        assert_eq!(guarded.evaluate(119.0, 50.0), Evaluation::Innocent);
    }
}
