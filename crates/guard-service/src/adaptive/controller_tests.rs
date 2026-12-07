use super::*;
use crate::adaptive::baseline::Baseline;
use crate::adaptive::constants::DEGRADE_THRESHOLD_MS;
use crate::adaptive::signals::ProcessSample;
use radial_core::guard::ProtectedContext;

fn baseline(ms: f64) -> Option<Baseline> {
    Some(Baseline {
        internet_ms: ms,
        gateway_ms: Some(1.0),
        samples: 10,
        saved_unix_s: 1_000,
    })
}

fn controller(ms: f64) -> AdaptiveController {
    AdaptiveController::new(
        AdaptiveMemory::default(),
        TuningGate::default(),
        baseline(ms),
    )
}

fn sample(tx: u64, rx: u64) -> ProcessSample {
    ProcessSample {
        pid: 4000,
        exe: "sync.exe".into(),
        tx_bps: tx,
        rx_bps: rx,
        start_time: Some(133_485_408_000_000_000),
        full_path: Some(r"C:\Apps\sync.exe".into()),
        in_active_session: true,
        ..Default::default()
    }
}

fn signals(ms: f64, process: ProcessSample) -> SessionSignals {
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
        processes: vec![process],
        ..Default::default()
    }
}

fn assert_degraded(controller: &mut AdaptiveController, s: &SessionSignals) -> String {
    // The median must stay above the threshold for the full timeout.
    assert!(controller.tick(s, 0, 2_000, "t0").is_empty());
    let commands = controller.tick(s, 5_000, 2_000, "t0");
    let throttle = commands
        .iter()
        .find_map(|command| match command {
            AdaptiveCommand::Throttle { action_id, .. } => Some(action_id.clone()),
            _ => None,
        })
        .expect("degradation must start with a throttle");
    controller.on_result(&throttle, true, 5_000, 2_000, "t0");
    throttle
}

#[test]
fn measured_improvement_near_baseline_is_kept_and_convicted() {
    let mut controller = controller(40.0);
    let mut s = signals(100.0, sample(900_000, 100_000));
    let throttle = assert_degraded(&mut controller, &s);

    for now in (6_000..=17_000).step_by(1_000) {
        s.internet_median_ms = Some(45.0);
        controller.tick(&s, now, 2_010, "t1");
    }

    let report = controller.report();
    assert_eq!(report.actions.len(), 1);
    assert_eq!(report.actions[0].id, throttle);
    assert!(report.actions[0].active);
    assert_eq!(report.actions[0].ping_after_ms, Some(45.0));
    assert!(report.decisions.iter().any(|d| d.action == "keep"));
    assert!(controller
        .memory()
        .lookup("sync.exe", r"C:\Apps\sync.exe")
        .is_some_and(|entry| entry.convictions == 1));
}

#[test]
fn launcher_gets_tcp_only_throttle_and_is_never_suspended() {
    let mut controller = controller(40.0);
    let mut launcher = sample(50_000, 900_000);
    launcher.exe = "RadialLauncher.exe".into();
    launcher.full_path = Some(r"C:\Apps\RadialLauncher.exe".into());
    let mut s = signals(100.0, launcher);

    assert!(controller.tick(&s, 0, 2_000, "t0").is_empty());
    let commands = controller.tick(&s, 5_000, 2_000, "t0");
    let (action_id, tcp_only) = commands
        .iter()
        .find_map(|command| match command {
            AdaptiveCommand::Throttle {
                action_id,
                tcp_only,
                ..
            } => Some((action_id.clone(), *tcp_only)),
            _ => None,
        })
        .expect("launcher must be a TCP-only throttle candidate");
    assert!(tcp_only);
    controller.on_result(&action_id, true, 5_000, 2_000, "t0");

    for now in (6_000..=17_000).step_by(1_000) {
        s.internet_median_ms = Some(100.0);
        controller.tick(&s, now, 2_010, "t1");
    }
    assert!(!controller
        .report()
        .actions
        .iter()
        .any(|action| action.kind == "suspend"));
    assert!(controller
        .report()
        .decisions
        .iter()
        .any(|decision| decision.action == "restore"));
}

#[test]
fn no_improvement_download_escalates_to_suspend_then_restores_both() {
    let mut controller = controller(40.0);
    let mut s = signals(100.0, sample(100_000, 900_000));
    let throttle = assert_degraded(&mut controller, &s);

    for now in (6_000..=17_000).step_by(1_000) {
        s.internet_median_ms = Some(100.0);
        controller.tick(&s, now, 2_010, "t1");
    }
    let suspend = controller
        .report()
        .actions
        .iter()
        .find(|action| action.kind == "suspend")
        .map(|action| action.id.clone())
        .expect("download candidate must escalate to suspension");
    controller.on_result(&suspend, true, 15_000, 2_012, "t1");

    let mut restored = Vec::new();
    for (now, ms) in [(27_000, 100.0), (28_000, 100.0), (29_000, 100.0)] {
        s.internet_median_ms = Some(ms);
        restored.extend(controller.tick(&s, now, 2_022, "t2"));
    }

    let restored_ids: Vec<String> = restored
        .iter()
        .filter_map(|command| match command {
            AdaptiveCommand::Restore { action_id } => Some(action_id.clone()),
            _ => None,
        })
        .collect();
    assert!(restored_ids.contains(&throttle));
    assert!(restored_ids.contains(&suspend));
    assert!(controller.report().actions.is_empty());
    assert!(controller
        .memory()
        .is_innocent("sync.exe", r"C:\Apps\sync.exe", 2_022));
}

#[test]
fn tunnel_detection_stands_down_without_commands() {
    let mut controller = controller(40.0);
    let mut s = signals(100.0, sample(900_000, 100_000));
    s.tunnel_detected = true;
    assert!(controller.tick(&s, 0, 2_000, "t0").is_empty());
    assert!(controller.report().external_cause.unwrap().contains("VPN"));
}

#[test]
fn normal_rtt_gradually_restores_kept_actions() {
    let mut controller = controller(40.0);
    let mut s = signals(100.0, sample(900_000, 100_000));
    let throttle = assert_degraded(&mut controller, &s);
    for now in (6_000..=17_000).step_by(1_000) {
        s.internet_median_ms = Some(45.0);
        controller.tick(&s, now, 2_010, "t1");
    }
    assert_eq!(controller.report().actions.len(), 1);

    s.processes.clear();
    s.internet_median_ms = Some(42.0);
    controller.tick(&s, 20_000, 2_020, "t2");
    let commands = controller.tick(&s, 50_000, 2_050, "t3");
    assert_eq!(
        commands,
        vec![AdaptiveCommand::Restore {
            action_id: throttle
        }]
    );
    assert!(controller.report().actions.is_empty());
}

#[test]
fn default_gate_never_emits_tuning_commands() {
    let mut controller = controller(40.0);
    let s = signals(100.0, sample(900_000, 100_000));
    let commands = controller.tick(&s, 0, 2_000, "t0");
    assert!(commands.iter().all(|command| !matches!(
        command,
        AdaptiveCommand::Dscp { .. }
            | AdaptiveCommand::TuningTcpAck { .. }
            | AdaptiveCommand::TuningCoreParking { .. }
    )));
}

#[test]
fn measured_gate_emits_tuning_once() {
    let mut gate = TuningGate {
        dscp_game: true,
        tcp_ack: true,
        runs: crate::adaptive::constants::TUNING_MIN_RUNS,
        improvement_pct: crate::adaptive::constants::TUNING_MIN_IMPROVEMENT_PCT,
        ..Default::default()
    };
    gate.core_parking = true;
    let mut controller = AdaptiveController::new(AdaptiveMemory::default(), gate, baseline(40.0));
    let mut s = signals(40.0, sample(100_000, 100_000));
    s.active_interface = Some("{iface}".into());
    s.on_ac_power = true;
    let first = controller.tick(&s, 0, 2_000, "t0");
    assert!(first
        .iter()
        .any(|c| matches!(c, AdaptiveCommand::Dscp { .. })));
    assert!(first
        .iter()
        .any(|c| matches!(c, AdaptiveCommand::TuningTcpAck { .. })));
    assert!(first
        .iter()
        .any(|c| matches!(c, AdaptiveCommand::TuningCoreParking { .. })));
    assert!(controller.tick(&s, 1_000, 2_001, "t1").is_empty());
}

#[test]
fn user_restore_removes_action_and_marks_innocent() {
    let mut controller = controller(40.0);
    let mut s = signals(100.0, sample(900_000, 100_000));
    let throttle = assert_degraded(&mut controller, &s);
    for now in (6_000..=17_000).step_by(1_000) {
        s.internet_median_ms = Some(45.0);
        controller.tick(&s, now, 2_010, "t1");
    }
    controller.on_user_restore(&throttle, 2_020, "t2");
    assert!(controller.report().actions.is_empty());
    assert!(controller
        .memory()
        .is_innocent("sync.exe", r"C:\Apps\sync.exe", 2_020));
    assert!(controller
        .report()
        .decisions
        .iter()
        .any(|decision| decision.action == "user_restore"));
}

#[test]
fn quiet_session_exports_a_baseline_only_when_no_action_is_active() {
    let mut controller = controller(40.0);
    let s = signals(40.0, sample(100_000, 100_000));
    for now in 0..31 {
        controller.tick(&s, now * 1_000, 2_000 + now, "t");
    }
    let exported = controller.finish_session(30_000, 2_100).unwrap();
    assert_eq!(exported.internet_ms, 40.0);
    assert!(exported.samples >= crate::adaptive::constants::MIN_BASELINE_SAMPLES);

    let mut busy = controller;
    let s = signals(100.0, sample(900_000, 100_000));
    for now in 0..6 {
        busy.tick(&s, now * 1_000, 2_000 + now, "t");
    }
    assert!(busy.finish_session(5_000, 2_100).is_none());
}

#[test]
#[allow(clippy::assertions_on_constants)]
fn degradation_threshold_boundary_is_exact() {
    assert!(100.0 > 40.0 + DEGRADE_THRESHOLD_MS);
    let mut controller = controller(40.0);
    let s = signals(40.0 + DEGRADE_THRESHOLD_MS, sample(900_000, 100_000));
    assert!(controller.tick(&s, 0, 2_000, "t0").is_empty());
}
