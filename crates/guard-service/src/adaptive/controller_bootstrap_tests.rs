//! Regression test: a first session without a saved baseline must still export
//! one, otherwise no machine could ever bootstrap the adaptive controller.

use super::*;
use radial_core::guard::ProtectedContext;

fn quiet_signals(ms: f64) -> SessionSignals {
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
        ..Default::default()
    }
}

#[test]
fn first_session_without_baseline_exports_one_after_a_quiet_window() {
    let mut controller =
        AdaptiveController::new(AdaptiveMemory::default(), TuningGate::default(), None);
    let s = quiet_signals(40.0);
    for now in 0..31 {
        controller.tick(&s, now * 1_000, 2_000 + now, "t");
    }
    assert!(controller.report().actions.is_empty());
    let exported = controller
        .finish_session(30_000, 2_100)
        .expect("a quiet first session must export a baseline");
    assert_eq!(exported.internet_ms, 40.0);
    assert!(exported.samples >= crate::adaptive::constants::MIN_BASELINE_SAMPLES);
}
