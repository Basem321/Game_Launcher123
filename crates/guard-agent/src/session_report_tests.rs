use super::*;

#[test]
fn first_report_is_always_sent() {
    let current: Context = (vec![120], Some(9988));
    assert!(report_due(None, &current, Duration::ZERO));
}

#[test]
fn unchanged_report_waits_for_the_refresh_interval() {
    let current: Context = (vec![120], Some(9988));
    assert!(!report_due(
        Some(&current),
        &current,
        Duration::from_secs(1)
    ));
    assert!(report_due(Some(&current), &current, REFRESH));
}

#[test]
fn a_changed_pid_set_is_sent_immediately() {
    let previous: Context = (vec![120], Some(9988));
    let audio_changed: Context = (vec![120, 4520], Some(9988));
    let foreground_changed: Context = (vec![120], Some(7777));
    assert!(report_due(Some(&previous), &audio_changed, Duration::ZERO));
    assert!(report_due(
        Some(&previous),
        &foreground_changed,
        Duration::ZERO
    ));
}

#[test]
fn the_collected_report_never_carries_system_pids() {
    let (audio, foreground) = collect();
    assert!(audio.iter().all(|pid| *pid > 4));
    assert!(foreground.is_none_or(|pid| pid > 4));
}

#[test]
fn an_empty_report_is_a_real_change() {
    let previous: Context = (vec![120], Some(9988));
    let empty: Context = (Vec::new(), None);
    assert!(report_due(Some(&previous), &empty, Duration::ZERO));
}
