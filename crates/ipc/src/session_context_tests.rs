use super::*;

#[test]
fn sanitize_drops_system_pids_and_duplicates() {
    let pids = [0, 1, 4, 5, 5, 6, 900, 6];
    assert_eq!(sanitize_pids(&pids), vec![5, 6, 900]);
}

#[test]
fn sanitize_is_bounded_by_the_wire_cap() {
    let pids: Vec<u32> = (100..100 + MAX_SESSION_PIDS as u32 + 20).collect();
    let kept = sanitize_pids(&pids);
    assert_eq!(kept.len(), MAX_SESSION_PIDS);
    assert_eq!(kept[0], 100);
    assert_eq!(
        kept[MAX_SESSION_PIDS - 1],
        100 + MAX_SESSION_PIDS as u32 - 1
    );
}

#[test]
fn empty_input_stays_empty() {
    assert!(sanitize_pids(&[]).is_empty());
    assert!(sanitize_pids(&[0, 1, 2, 3, 4]).is_empty());
}

#[test]
fn current_process_is_a_real_pid_and_never_system() {
    assert!(current_pid() > MIN_REPORTED_PID);
}

#[test]
fn foreground_pid_is_absent_or_a_real_process() {
    if let Some(pid) = foreground_pid() {
        assert!(pid > MIN_REPORTED_PID);
    }
}

#[test]
fn audio_pids_are_sanitized_before_they_are_returned() {
    // Whatever the machine is playing, the report never carries a system PID.
    for pid in active_audio_pids().unwrap_or_default() {
        assert!(pid > MIN_REPORTED_PID);
    }
}
