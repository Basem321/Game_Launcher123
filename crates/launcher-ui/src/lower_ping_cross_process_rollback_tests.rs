//! Cross-process rollback and 3-process tests D-E: fault-injected ON
//! rollback preserves unrelated updates, and three independent processes
//! change different fields without lost updates.

use super::*;
use std::collections::HashSet;

fn lock_serial() -> std::sync::MutexGuard<'static, ()> {
    CROSS_PROCESS_SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn cross_process_rollback_preserves_concurrent_unrelated_updates() {
    let _serial = lock_serial();
    for iteration in 0..3 {
        let (base, data, trace) = setup(&format!("d-{iteration}"));
        let mut on = spawn_child(
            "A-on-fail",
            "lower_ping_on",
            &data,
            &trace,
            &[("RADIAL_TX_TEST_FAIL_FEATURES_WRITE", "1")],
        );
        let mut feature = spawn_child(
            "B-feature",
            "feature_field",
            &data,
            &trace,
            &[
                ("RADIAL_TX_FIELD", "cinematic_mode"),
                ("RADIAL_TX_VALUE", "true"),
            ],
        );
        let mut settings_upd = spawn_child(
            "C-settings",
            "settings_field",
            &data,
            &trace,
            &[
                ("RADIAL_TX_FIELD", "soundVolume"),
                ("RADIAL_TX_VALUE", "0.66"),
            ],
        );
        on.send_go();
        feature.send_go();
        settings_upd.send_go();
        let on_result = on.result();
        let feature_result = feature.result();
        let settings_result = settings_upd.result();
        assert_eq!(on.wait_exit(), Some(0), "A exit: {on_result}");
        assert_eq!(feature.wait_exit(), Some(0), "B exit: {feature_result}");
        assert_eq!(
            settings_upd.wait_exit(),
            Some(0),
            "C exit: {settings_result}"
        );
        assert!(
            on_result["ok"] == false,
            "fault-injected ON must fail: {on_result}"
        );
        let error = on_result["error"].as_str().unwrap_or_default();
        assert!(error.contains("Rolled back LowerPingEnabled"), "{error}");
        assert!(
            error.contains("unrelated settings were left untouched"),
            "{error}"
        );
        assert!(feature_result["ok"] == true, "{feature_result}");
        assert!(settings_result["ok"] == true, "{settings_result}");
        assert_trace_mutual_exclusion(&trace);
        let settings = read_json(&data, "settings.json");
        let features = read_json(&data, "features.json");
        assert_eq!(settings["LowerPingEnabled"], false, "iter {iteration}");
        assert_eq!(features["network_path_engine"], false, "iter {iteration}");
        assert_eq!(
            features["cinematic_mode"], true,
            "B feature update survives rollback"
        );
        let volume = settings["SoundVolume"].as_f64().expect("SoundVolume");
        assert!(
            (volume - 0.66).abs() < 0.001,
            "C settings update survives rollback: {settings}"
        );
        assert_eq!(settings["UnknownFutureKey"], 7);
        assert_eq!(settings["Nested"]["keep"], true);
        assert_eq!(features["UnknownFeatureKey"], "keep");
        cleanup(&base);
    }
    // Ordered variant: unrelated updates finish BEFORE the failing ON, so
    // its rollback must not restore a stale full settings/features object.
    let (base, data, trace) = setup("d-ordered");
    let mut feature = spawn_child(
        "B-feature",
        "feature_field",
        &data,
        &trace,
        &[
            ("RADIAL_TX_FIELD", "cinematic_mode"),
            ("RADIAL_TX_VALUE", "true"),
        ],
    );
    let feature_result = feature.go_result();
    assert!(feature_result["ok"] == true, "{feature_result}");
    assert_eq!(feature.wait_exit(), Some(0));
    let mut settings_upd = spawn_child(
        "C-settings",
        "settings_field",
        &data,
        &trace,
        &[
            ("RADIAL_TX_FIELD", "soundVolume"),
            ("RADIAL_TX_VALUE", "0.55"),
        ],
    );
    let settings_result = settings_upd.go_result();
    assert!(settings_result["ok"] == true, "{settings_result}");
    assert_eq!(settings_upd.wait_exit(), Some(0));
    let mut on = spawn_child(
        "A-on-fail",
        "lower_ping_on",
        &data,
        &trace,
        &[("RADIAL_TX_TEST_FAIL_FEATURES_WRITE", "1")],
    );
    let on_result = on.go_result();
    assert_eq!(on.wait_exit(), Some(0), "A exit: {on_result}");
    assert!(on_result["ok"] == false, "{on_result}");
    assert_trace_mutual_exclusion(&trace);
    let settings = read_json(&data, "settings.json");
    let features = read_json(&data, "features.json");
    assert_eq!(settings["LowerPingEnabled"], false);
    assert_eq!(features["network_path_engine"], false);
    assert_eq!(features["cinematic_mode"], true);
    assert!((settings["SoundVolume"].as_f64().unwrap() - 0.55).abs() < 0.001);
    assert_eq!(settings["UnknownFutureKey"], 7);
    assert_eq!(features["UnknownFeatureKey"], "keep");
    cleanup(&base);
}

#[test]
fn cross_process_three_processes_preserve_all_independent_updates() {
    let _serial = lock_serial();
    for iteration in 0..3 {
        let (base, data, trace) = setup(&format!("e-{iteration}"));
        let mut on = spawn_child("P1-on", "lower_ping_on", &data, &trace, &[]);
        let mut feature = spawn_child(
            "P2-feature",
            "feature_field",
            &data,
            &trace,
            &[
                ("RADIAL_TX_FIELD", "themes_json"),
                ("RADIAL_TX_VALUE", "true"),
            ],
        );
        let mut settings_upd = spawn_child(
            "P3-settings",
            "settings_field",
            &data,
            &trace,
            &[
                ("RADIAL_TX_FIELD", "soundVolume"),
                ("RADIAL_TX_VALUE", "0.82"),
            ],
        );
        let pids: HashSet<u32> = [on.pid, feature.pid, settings_upd.pid]
            .into_iter()
            .collect();
        assert_eq!(pids.len(), 3, "three distinct OS processes");
        on.send_go();
        feature.send_go();
        settings_upd.send_go();
        let r1 = on.result();
        let r2 = feature.result();
        let r3 = settings_upd.result();
        assert_eq!(on.wait_exit(), Some(0), "P1 exit: {r1}");
        assert_eq!(feature.wait_exit(), Some(0), "P2 exit: {r2}");
        assert_eq!(settings_upd.wait_exit(), Some(0), "P3 exit: {r3}");
        assert!(
            r1["ok"] == true && r2["ok"] == true && r3["ok"] == true,
            "{r1} {r2} {r3}"
        );
        assert_trace_mutual_exclusion(&trace);
        let trace_pids: HashSet<u32> = trace_entries(&trace)
            .iter()
            .map(|(_, pid, _, _)| *pid)
            .collect();
        assert_eq!(trace_pids, pids, "trace must cover all three processes");
        let settings = read_json(&data, "settings.json");
        let features = read_json(&data, "features.json");
        assert_eq!(settings["LowerPingEnabled"], true, "iter {iteration}");
        assert_eq!(features["network_path_engine"], true, "iter {iteration}");
        assert_eq!(
            features["themes_json"], true,
            "independent feature update kept"
        );
        assert!((settings["SoundVolume"].as_f64().unwrap() - 0.82).abs() < 0.001);
        assert_eq!(settings["UnknownFutureKey"], 7);
        assert_eq!(settings["Nested"]["keep"], true);
        assert_eq!(features["UnknownFeatureKey"], "keep");
        assert_eq!(features["use_tauri_launcher"], true);
        cleanup(&base);
    }
}
