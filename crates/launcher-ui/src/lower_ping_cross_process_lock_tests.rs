//! Cross-process lock tests G-I: separate data directories,
//! equivalent path aliases, and restart/recovery.

use super::*;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

fn lock_serial() -> std::sync::MutexGuard<'static, ()> {
    CROSS_PROCESS_SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn cross_process_separate_data_directories_do_not_block() {
    let _serial = lock_serial();
    let (base_a, data_a, trace_a) = setup("g-a");
    let (base_b, data_b, trace_b) = setup("g-b");
    let mut holder = spawn_child("A-hold", "hold_lock", &data_a, &trace_a, &[]);
    holder.send_go();
    holder.expect_line("LOCKED ", Duration::from_secs(30));
    // While A holds data_a's mutex, B must complete on data_b without waiting.
    let mut on_b = spawn_child(
        "B-on",
        "lower_ping_on",
        &data_b,
        &trace_b,
        &[("RADIAL_TX_TEST_LOCK_TIMEOUT_MS", "2000")],
    );
    let result_b = on_b.go_result();
    assert_eq!(on_b.wait_exit(), Some(0), "B exit: {result_b}");
    assert!(
        result_b["ok"] == true,
        "independent data dir must not block: {result_b}"
    );
    let settings_a = read_json(&data_a, "settings.json");
    let features_a = read_json(&data_a, "features.json");
    assert_eq!(
        settings_a["LowerPingEnabled"], false,
        "data_a untouched by B"
    );
    assert_eq!(features_a["network_path_engine"], false);
    let settings_b = read_json(&data_b, "settings.json");
    let features_b = read_json(&data_b, "features.json");
    assert_eq!(settings_b["LowerPingEnabled"], true);
    assert_eq!(features_b["network_path_engine"], true);
    assert_eq!(holder.release_and_wait(), Some(0));
    assert_trace_mutual_exclusion(&trace_a);
    assert_trace_mutual_exclusion(&trace_b);
    cleanup(&base_a);
    cleanup(&base_b);
}

#[test]
fn cross_process_equivalent_data_directory_paths_share_lock() {
    let _serial = lock_serial();
    let base = test_root("h-alias");
    let data = base.join("DataDir");
    let nested = data.join("nested");
    fs::create_dir_all(&nested).unwrap();
    seed_stores(&data);
    let trace = base.join("tx-trace.log");
    let alias_dotdot = nested.join("..");
    let alias_forward = PathBuf::from(format!("{}/", data.to_string_lossy().replace('\\', "/")));
    let alias_upper = PathBuf::from(data.to_string_lossy().to_uppercase());
    let mut holder = spawn_child("A-hold", "hold_lock", &data, &trace, &[]);
    holder.send_go();
    holder.expect_line("LOCKED ", Duration::from_secs(30));
    for alias in [&alias_dotdot, &alias_forward, &alias_upper] {
        let mut blocked = spawn_child(
            "B-alias",
            "lower_ping_on",
            alias,
            &trace,
            &[("RADIAL_TX_TEST_LOCK_TIMEOUT_MS", "250")],
        );
        let result = blocked.go_result();
        assert_eq!(blocked.wait_exit(), Some(0), "alias exit: {result}");
        assert!(
            result["ok"] == false,
            "alias {alias:?} must map to the same mutex as the canonical dir: {result}"
        );
        let error = result["error"].as_str().unwrap_or_default();
        assert!(error.contains("busy or locked"), "alias {alias:?}: {error}");
    }
    let settings_held = read_json(&data, "settings.json");
    assert_eq!(
        settings_held["LowerPingEnabled"], false,
        "blocked aliases wrote nothing"
    );
    assert_eq!(holder.release_and_wait(), Some(0));
    let mut on = spawn_child("C-alias-on", "lower_ping_on", &alias_dotdot, &trace, &[]);
    let result = on.go_result();
    assert_eq!(on.wait_exit(), Some(0), "alias ON exit: {result}");
    assert!(result["ok"] == true, "{result}");
    let settings = read_json(&data, "settings.json");
    let features = read_json(&data, "features.json");
    assert_eq!(settings["LowerPingEnabled"], true);
    assert_eq!(features["network_path_engine"], true);
    assert_trace_mutual_exclusion(&trace);
    cleanup(&base);
}

#[test]
fn cross_process_restart_and_recovery_paths() {
    let _serial = lock_serial();
    let (base, data, trace) = setup("i-restart");
    // Successful ON seen by a fresh process.
    let mut on = spawn_child("A-on", "lower_ping_on", &data, &trace, &[]);
    let on_result = on.go_result();
    assert_eq!(on.wait_exit(), Some(0), "ON exit: {on_result}");
    assert!(on_result["ok"] == true, "{on_result}");
    let mut inspect = spawn_child("B-inspect", "inspect", &data, &trace, &[]);
    let view = inspect.go_result();
    assert_eq!(inspect.wait_exit(), Some(0), "inspect exit: {view}");
    assert_eq!(view["lowerPingEnabled"], true);
    assert_eq!(view["networkPathEngine"], true);
    assert_eq!(view["degraded"], false);
    assert_eq!(view["gameGuardEnabled"], true);
    // Successful OFF seen by a fresh process: LowerPing off, engine flag
    // and Guard setting untouched.
    let mut off = spawn_child("C-off", "lower_ping_off", &data, &trace, &[]);
    let off_result = off.go_result();
    assert_eq!(off.wait_exit(), Some(0), "OFF exit: {off_result}");
    assert!(off_result["ok"] == true, "{off_result}");
    let mut inspect = spawn_child("D-inspect", "inspect", &data, &trace, &[]);
    let view = inspect.go_result();
    assert_eq!(inspect.wait_exit(), Some(0), "inspect exit: {view}");
    assert_eq!(view["lowerPingEnabled"], false);
    assert_eq!(
        view["networkPathEngine"], true,
        "OFF preserves independent engine flag"
    );
    assert_eq!(view["degraded"], false);
    assert_eq!(view["gameGuardEnabled"], true);
    // Rollback path: fault-injected ON rolls back only LowerPingEnabled.
    let mut failing = spawn_child(
        "E-on-fail",
        "lower_ping_on",
        &data,
        &trace,
        &[("RADIAL_TX_TEST_FAIL_FEATURES_WRITE", "1")],
    );
    let failed = failing.go_result();
    assert_eq!(failing.wait_exit(), Some(0), "failed ON exit: {failed}");
    assert!(failed["ok"] == false, "{failed}");
    let error = failed["error"].as_str().unwrap_or_default();
    assert!(error.contains("Rolled back LowerPingEnabled"), "{error}");
    let mut inspect = spawn_child("F-inspect", "inspect", &data, &trace, &[]);
    let view = inspect.go_result();
    assert_eq!(inspect.wait_exit(), Some(0), "inspect exit: {view}");
    assert_eq!(view["lowerPingEnabled"], false);
    assert_eq!(
        view["networkPathEngine"], true,
        "rollback leaves engine flag untouched"
    );
    assert_eq!(view["degraded"], false);
    assert_eq!(view["soundVolume"], 0.4);
    assert_eq!(view["gameGuardEnabled"], true);
    assert_eq!(view["cinematicMode"], false);
    let raw = view["settingsRaw"].as_object().expect("settingsRaw object");
    assert_eq!(raw["UnknownFutureKey"], 7);
    assert_eq!(raw["Nested"]["keep"], true);
    let raw_features = view["featuresRaw"].as_object().expect("featuresRaw object");
    assert_eq!(raw_features["UnknownFeatureKey"], "keep");
    assert_trace_mutual_exclusion(&trace);
    cleanup(&base);
}
