//! End-to-end simulation without Windows APIs: degraded RTT, innocent
//! candidate restored, guilty candidate kept, then session rollback empties the
//! journal and every simulated mutation.

use super::baseline::Baseline;
use super::controller::{AdaptiveCommand, AdaptiveController};
use super::memory::AdaptiveMemory;
use super::signals::{ProcessSample, SessionSignals};
use super::tuning::TuningGate;
use radial_core::guard::{GameRef, Journal, JournalChange, JournalState, ProtectedContext};
use std::collections::BTreeMap;

fn baseline(ms: f64) -> Option<Baseline> {
    Some(Baseline {
        internet_ms: ms,
        gateway_ms: Some(1.0),
        samples: 10,
        saved_unix_s: 1_000,
    })
}

fn process(exe: &str, tx: u64, rx: u64) -> ProcessSample {
    ProcessSample {
        pid: 4000,
        exe: exe.into(),
        tx_bps: tx,
        rx_bps: rx,
        start_time: Some(133_485_408_000_000_000),
        full_path: Some(format!(r"C:\Apps\{exe}")),
        in_active_session: true,
        ..Default::default()
    }
}

fn signals(ms: f64, processes: Vec<ProcessSample>) -> SessionSignals {
    SessionSignals {
        internet_median_ms: Some(ms),
        internet_ms: Some(ms),
        game_exe: Some("game.exe".into()),
        launcher_exe: Some("RadialLauncher.exe".into()),
        session_started_unix_ms: 1_704_067_200_000,
        protected: ProtectedContext {
            game_pid: Some(1),
            game_exe: Some("game.exe".into()),
            ..Default::default()
        },
        processes,
        ..Default::default()
    }
}

struct FakeHost {
    applied: BTreeMap<String, JournalChange>,
    journal: Journal,
}

impl FakeHost {
    fn new() -> Self {
        Self {
            applied: BTreeMap::new(),
            journal: Journal::new(
                "simulated-session".into(),
                "2026-12-06T00:00:00Z".into(),
                "balanced".into(),
                GameRef {
                    pid: Some(1),
                    exe: "game.exe".into(),
                },
            ),
        }
    }

    fn apply(&mut self, command: &AdaptiveCommand) {
        let id = command.action_id().to_string();
        match command {
            AdaptiveCommand::Restore { .. } => self.restore(&id),
            AdaptiveCommand::Throttle { .. } | AdaptiveCommand::Dscp { .. } => {
                let change = JournalChange::QosPolicy {
                    name: format!("RadialGuard-adaptive-{id}"),
                    action_id: id.clone(),
                };
                self.record(id, change);
            }
            AdaptiveCommand::Suspend {
                pid,
                exe,
                start_time,
                ..
            } => {
                let change = JournalChange::ProcessSuspended {
                    pid: *pid,
                    exe: exe.clone(),
                    start_time: *start_time,
                    action_id: id.clone(),
                };
                self.record(id, change);
            }
            AdaptiveCommand::TuningTcpAck { interface, .. } => {
                let change = JournalChange::TuningRegistry {
                    key: format!("SYSTEM\\...\\Interfaces\\{interface}"),
                    value: "TcpAckFrequency".into(),
                    original: None,
                    action_id: id.clone(),
                };
                self.record(id, change);
            }
            AdaptiveCommand::TuningCoreParking { .. } => {
                let change = JournalChange::CoreParking {
                    original: Some(100),
                    action_id: id.clone(),
                };
                self.record(id, change);
            }
        }
    }

    fn record(&mut self, id: String, change: JournalChange) {
        self.journal.changes.push(change.clone());
        self.applied.insert(id, change);
    }

    fn restore(&mut self, id: &str) {
        self.applied.remove(id);
        self.journal
            .changes
            .retain(|change| change_action_id(change) != Some(id));
    }

    fn rollback_all(&mut self) {
        let applied = &mut self.applied;
        let errors = self.journal.rollback_with(|change| {
            let id = match change {
                JournalChange::QosPolicy { action_id, .. }
                | JournalChange::ProcessSuspended { action_id, .. }
                | JournalChange::TuningRegistry { action_id, .. }
                | JournalChange::CoreParking { action_id, .. } => action_id,
                JournalChange::Service { .. } | JournalChange::Registry { .. } => "",
            };
            applied.remove(id);
            Ok(())
        });
        assert!(errors.is_empty());
    }
}

fn change_action_id(change: &JournalChange) -> Option<&str> {
    match change {
        JournalChange::QosPolicy { action_id, .. }
        | JournalChange::ProcessSuspended { action_id, .. }
        | JournalChange::TuningRegistry { action_id, .. }
        | JournalChange::CoreParking { action_id, .. } => Some(action_id),
        JournalChange::Service { .. } | JournalChange::Registry { .. } => None,
    }
}

fn drive(
    controller: &mut AdaptiveController,
    host: &mut FakeHost,
    s: &SessionSignals,
    now_ms: u64,
    unix_s: u64,
) -> Vec<String> {
    let commands = controller.tick(s, now_ms, unix_s, "2026-12-06T00:00:00Z");
    let mut ids = Vec::new();
    for command in &commands {
        host.apply(command);
        ids.push(command.action_id().to_string());
        let _ = controller.on_result(
            command.action_id(),
            true,
            now_ms,
            unix_s,
            "2026-12-06T00:00:00Z",
        );
    }
    ids
}

#[test]
fn simulated_session_restores_innocent_keeps_guilty_and_empties_the_journal() {
    let mut controller = AdaptiveController::new(
        AdaptiveMemory::default(),
        TuningGate::default(),
        baseline(40.0),
    );
    let mut host = FakeHost::new();
    let innocent = process("backup.exe", 900_000, 0);
    let guilty = process("sync.exe", 800_000, 0);
    let s = signals(100.0, vec![innocent.clone(), guilty.clone()]);

    assert!(drive(&mut controller, &mut host, &s, 0, 2_000).is_empty());
    assert_eq!(drive(&mut controller, &mut host, &s, 5_000, 2_000).len(), 1);
    assert_eq!(controller.report().actions.len(), 1);
    assert_eq!(controller.report().actions[0].exe, "backup.exe");

    // Innocent: ten seconds pass with no improvement, then a restore.
    for (now, ms) in [(15_000, 100.0), (16_000, 100.0), (17_000, 100.0)] {
        let mut step = s.clone();
        step.internet_median_ms = Some(ms);
        drive(&mut controller, &mut host, &step, now, 2_010);
    }
    assert!(controller.report().actions.is_empty());
    assert!(host.applied.is_empty());
    assert!(controller
        .report()
        .decisions
        .iter()
        .any(|decision| decision.action == "restore"));

    // Cooldown ends, the next ranked candidate is measured and kept.
    let mut step = s.clone();
    step.internet_median_ms = Some(100.0);
    assert_eq!(
        drive(&mut controller, &mut host, &step, 47_000, 2_030).len(),
        1
    );
    assert_eq!(controller.report().actions[0].exe, "sync.exe");
    for (now, ms) in (53_000..=59_000).step_by(1_000).map(|now| (now, 45.0)) {
        let mut improved = s.clone();
        improved.internet_median_ms = Some(ms);
        improved.processes[0].tx_bps = 0;
        drive(&mut controller, &mut host, &improved, now, 2_040);
    }
    assert!(controller
        .report()
        .decisions
        .iter()
        .any(|decision| decision.action == "keep"));
    assert_eq!(controller.report().actions.len(), 1);

    // Normal RTT with no candidate over the byte floor: gradual restore.
    let quiet = signals(
        45.0,
        vec![process("backup.exe", 0, 0), process("sync.exe", 0, 0)],
    );
    for now in (60_000..=95_000).step_by(1_000) {
        drive(&mut controller, &mut host, &quiet, now, 2_050);
    }
    assert!(controller.report().actions.is_empty());

    host.rollback_all();
    assert!(host.applied.is_empty());
    assert!(host.journal.changes.is_empty());
    assert_eq!(host.journal.state, JournalState::RolledBack);
}
