//! Cross-process termination/timeout test F: process termination
//! releases the OS mutex (WAIT_ABANDONED), partial ON is detected as
//! degraded and recovered, and lock waits are bounded.

use super::*;
use std::time::Duration;

fn lock_serial() -> std::sync::MutexGuard<'static, ()> {
    CROSS_PROCESS_SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn cross_process_termination_releases_lock_and_recovers() {
    let _serial = lock_serial();
    // F1: child owns the real OS mutex and is terminated while holding it.
    let (base, data, trace) = setup("f-abandoned");
    let mut holder = spawn_child("A-hold", "hold_lock", &data, &trace, &[]);
    holder.send_go();
    let locked = holder.expect_line("LOCKED ", Duration::from_secs(30));
    assert_eq!(locked, format!("LOCKED {}", holder.pid));
    let holder_pid = holder.pid;
    // Start B first so it opens a handle to the named mutex and blocks
    // in WaitForSingleObject before A is terminated; that makes the
    // mutex object outlive A and exercises WAIT_ABANDONED explicitly.
    let mut on = spawn_child("B-on", "lower_ping_on_abandoned", &data, &trace, &[]);
    on.send_go();
    wait_for_trace_wait(&trace, on.pid, Duration::from_secs(15));
    let killed_code = holder.kill_and_wait();
    note_killed(&trace, holder_pid);
    assert_ne!(
        killed_code,
        Some(0),
        "terminated process must not report success"
    );
    let result = on.result();
    assert_eq!(on.wait_exit(), Some(0), "B exit: {result}");
    assert!(
        result["ok"] == true,
        "B must recover the abandoned lock: {result}"
    );
    assert_eq!(
        result["abandoned"], true,
        "WAIT_ABANDONED must be reported: {result}"
    );
    assert_eq!(result["lowerPingEnabled"], true);
    assert_eq!(result["networkPathEngine"], true);
    assert_trace_mutual_exclusion(&trace);
    let entries = trace_entries(&trace);
    assert!(
        entries
            .iter()
            .any(|(kind, pid, _, abandoned)| kind == "ACQUIRE"
                && *pid == holder_pid
                && !*abandoned),
        "holder must have acquired the mutex: {entries:?}"
    );
    assert!(
        entries
            .iter()
            .any(|(kind, pid, _, abandoned)| kind == "ACQUIRE" && *pid == on.pid && *abandoned),
        "B must acquire the abandoned mutex: {entries:?}"
    );
    let settings = read_json(&data, "settings.json");
    let features = read_json(&data, "features.json");
    assert_eq!(settings["LowerPingEnabled"], true);
    assert_eq!(features["network_path_engine"], true);
    cleanup(&base);

    // F2: child dies after writing LowerPingEnabled=true and before the
    // features write; the partial state is detected and recovered.
    let (base, data, trace) = setup("f-partial");
    let mut partial = spawn_child("A-partial", "partial_on_hold", &data, &trace, &[]);
    partial.send_go();
    let partial_line = partial.expect_line("PARTIAL ", Duration::from_secs(30));
    assert_eq!(partial_line, format!("PARTIAL {}", partial.pid));
    let partial_pid = partial.pid;
    let _ = partial.kill_and_wait();
    note_killed(&trace, partial_pid);
    let settings = read_json(&data, "settings.json");
    let features = read_json(&data, "features.json");
    assert_eq!(
        settings["LowerPingEnabled"], true,
        "partial first write persisted"
    );
    assert_eq!(
        features["network_path_engine"], false,
        "second write never happened"
    );
    let mut inspect = spawn_child("C-inspect", "inspect", &data, &trace, &[]);
    let view = inspect.go_result();
    assert_eq!(inspect.wait_exit(), Some(0), "inspect exit: {view}");
    assert!(view["ok"] == true, "{view}");
    assert_eq!(
        view["degraded"], true,
        "partial ON must be detected as degraded: {view}"
    );
    let mut off = spawn_child("D-off", "lower_ping_off", &data, &trace, &[]);
    let off_result = off.go_result();
    assert_eq!(off.wait_exit(), Some(0), "OFF exit: {off_result}");
    assert!(off_result["ok"] == true, "{off_result}");
    let mut on = spawn_child("E-on", "lower_ping_on", &data, &trace, &[]);
    let on_result = on.go_result();
    assert_eq!(on.wait_exit(), Some(0), "ON exit: {on_result}");
    assert!(on_result["ok"] == true, "{on_result}");
    let settings = read_json(&data, "settings.json");
    let features = read_json(&data, "features.json");
    assert_eq!(settings["LowerPingEnabled"], true);
    assert_eq!(features["network_path_engine"], true);
    assert_eq!(settings["UnknownFutureKey"], 7);
    assert_eq!(features["UnknownFeatureKey"], "keep");
    assert_trace_mutual_exclusion(&trace);
    let entries = trace_entries(&trace);
    assert!(entries
        .iter()
        .any(|(kind, pid, _, _)| kind == "ACQUIRE" && *pid == partial_pid));
    cleanup(&base);

    // F3: bounded timeout while another process holds the lock; the
    // blocked process reports a clear error and writes nothing.
    let (base, data, trace) = setup("f-timeout");
    let mut holder = spawn_child("A-hold", "hold_lock", &data, &trace, &[]);
    holder.send_go();
    holder.expect_line("LOCKED ", Duration::from_secs(30));
    let mut blocked = spawn_child(
        "B-timeout",
        "lower_ping_on",
        &data,
        &trace,
        &[("RADIAL_TX_TEST_LOCK_TIMEOUT_MS", "300")],
    );
    let blocked_result = blocked.go_result();
    assert_eq!(
        blocked.wait_exit(),
        Some(0),
        "timeout exit: {blocked_result}"
    );
    assert!(
        blocked_result["ok"] == false,
        "must fail while lock held: {blocked_result}"
    );
    let error = blocked_result["error"].as_str().unwrap_or_default();
    assert!(error.contains("busy or locked"), "{error}");
    let settings = read_json(&data, "settings.json");
    let features = read_json(&data, "features.json");
    assert_eq!(
        settings["LowerPingEnabled"], false,
        "timeout must not write"
    );
    assert_eq!(features["network_path_engine"], false);
    assert_eq!(holder.release_and_wait(), Some(0));
    let mut after = spawn_child("C-on", "lower_ping_on", &data, &trace, &[]);
    let after_result = after.go_result();
    assert_eq!(
        after.wait_exit(),
        Some(0),
        "after-release exit: {after_result}"
    );
    assert!(after_result["ok"] == true, "{after_result}");
    assert_trace_mutual_exclusion(&trace);
    cleanup(&base);
}
