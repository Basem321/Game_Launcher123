use super::*;

fn feed() -> SessionFeed {
    SessionFeed::default()
}

#[test]
fn fresh_report_from_the_active_session_is_returned() {
    let feed = feed();
    feed.record(2, &[120, 4520], Some(9988));
    let snapshot = feed.snapshot(Some(2), Instant::now()).unwrap();
    assert_eq!(snapshot.audio_pids, vec![120, 4520]);
    assert_eq!(snapshot.foreground_pid, Some(9988));
}

#[test]
fn stale_reports_are_ignored() {
    let feed = feed();
    feed.record(2, &[120], Some(9988));
    let later = Instant::now() + FEED_FRESH_FOR + Duration::from_millis(1);
    assert!(feed.snapshot(Some(2), later).is_none());
}

#[test]
fn reports_from_another_session_are_ignored() {
    let feed = feed();
    feed.record(3, &[120], Some(9988));
    assert!(feed.snapshot(Some(2), Instant::now()).is_none());
    assert!(feed.snapshot(None, Instant::now()).is_none());
}

#[test]
fn system_and_duplicate_pids_never_reach_the_exclusions() {
    let feed = feed();
    feed.record(2, &[0, 1, 4, 120, 120, 4520], Some(3));
    let snapshot = feed.snapshot(Some(2), Instant::now()).unwrap();
    assert_eq!(snapshot.audio_pids, vec![120, 4520]);
    assert_eq!(snapshot.foreground_pid, None);
}

#[test]
fn a_later_report_replaces_the_previous_one() {
    let feed = feed();
    feed.record(2, &[120], Some(9988));
    feed.record(2, &[4520], Some(7777));
    let snapshot = feed.snapshot(Some(2), Instant::now()).unwrap();
    assert_eq!(snapshot.audio_pids, vec![4520]);
    assert_eq!(snapshot.foreground_pid, Some(7777));
}

#[test]
fn an_empty_report_removes_the_previous_exclusions() {
    let feed = feed();
    feed.record(2, &[120], Some(9988));
    feed.record(2, &[], None);
    let snapshot = feed.snapshot(Some(2), Instant::now()).unwrap();
    assert!(snapshot.audio_pids.is_empty());
    assert_eq!(snapshot.foreground_pid, None);
}

#[test]
fn reported_audio_and_foreground_pids_become_exclusions() {
    use crate::adaptive::exclusions::{evaluate, ExclusionReason};
    use crate::adaptive::signals::{ProcessSample, SessionSignals};
    use radial_core::guard::ProtectedContext;

    let feed = feed();
    feed.record(2, &[4100], Some(4200));
    let context = feed.snapshot(Some(2), Instant::now()).unwrap();

    let sample = |pid: u32| ProcessSample {
        pid,
        exe: format!("app{pid}.exe"),
        tx_bps: 9_000_000,
        rx_bps: 9_000_000,
        start_time: Some(133_485_408_000_000_000),
        full_path: Some(format!(r"C:\Apps\app{pid}.exe")),
        in_active_session: true,
        has_audio: context.audio_pids.contains(&pid),
        is_foreground: context.foreground_pid == Some(pid),
        ..Default::default()
    };
    let signals = SessionSignals {
        protected: ProtectedContext::default(),
        ..Default::default()
    };

    assert_eq!(
        evaluate(&sample(4100), &signals),
        Err(ExclusionReason::AudioSession)
    );
    assert_eq!(
        evaluate(&sample(4200), &signals),
        Err(ExclusionReason::ForegroundOwner)
    );
    // A process the agent did not report stays eligible.
    assert!(evaluate(&sample(4300), &signals).is_ok());
}
