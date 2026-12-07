//! Degradation paths that decide between acting on a local offender and
//! recording an external cause. Split from `controller_tests.rs` to keep every
//! source file under the 300-line limit.

use super::*;
use crate::adaptive::baseline::Baseline;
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
fn degraded_with_no_eligible_offender_records_external_cause_and_acts_on_nothing() {
    let mut controller = controller(40.0);
    // One process under the byte floor and one excluded by an active audio
    // session: degradation exists but nothing local may be touched.
    let mut idle = sample(20_000, 20_000);
    idle.exe = "idle.exe".into();
    idle.full_path = Some(r"C:\Apps\idle.exe".into());
    let mut voice = sample(100_000_000, 20_000);
    voice.exe = "voice.exe".into();
    voice.full_path = Some(r"C:\Apps\voice.exe".into());
    voice.has_audio = true;
    let mut s = signals(100.0, idle);
    s.processes.push(voice);

    let mut commands = Vec::new();
    for now in [0u64, 5_000, 6_000, 7_000] {
        commands.extend(controller.tick(&s, now, 2_000, "t0"));
    }
    assert!(
        commands.is_empty(),
        "no action may be taken without an offender"
    );
    assert!(controller.report().actions.is_empty());
    let cause = controller.report().external_cause.unwrap_or_default();
    assert!(
        cause.contains("no eligible local offender"),
        "cause={cause}"
    );
    assert!(cause.contains("external"));
}

#[test]
fn degraded_with_an_eligible_offender_reports_no_external_cause() {
    let mut controller = controller(40.0);
    let s = signals(100.0, sample(900_000, 100_000));
    let throttle = assert_degraded(&mut controller, &s);
    controller.on_result(&throttle, true, 5_000, 2_000, "t0");
    assert!(controller.report().external_cause.is_none());
    assert_eq!(controller.report().actions.len(), 1);
}
