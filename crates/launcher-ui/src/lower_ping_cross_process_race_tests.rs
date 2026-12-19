//! Cross-process race tests A-E: concurrent Lower Ping ON/OFF, unrelated
//! feature/settings updates, rollback isolation, and 3-process updates.
//! Every child is a separate OS process running production lock + file
//! persistence; handshakes are pipes, never sleeps.

use super::*;

fn lock_serial() -> std::sync::MutexGuard<'static, ()> {
    CROSS_PROCESS_SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn cross_process_on_vs_off_serializes_transactions() {
    let _serial = lock_serial();
    for iteration in 0..5 {
        let (base, data, trace) = setup(&format!("a-{iteration}"));
        let mut on = spawn_child("A-on", "lower_ping_on", &data, &trace, &[]);
        let mut off = spawn_child("B-off", "lower_ping_off", &data, &trace, &[]);
        on.send_go();
        off.send_go();
        let on_result = on.result();
        let off_result = off.result();
        assert_eq!(on.wait_exit(), Some(0), "A exit: {on_result}");
        assert_eq!(off.wait_exit(), Some(0), "B exit: {off_result}");
        assert!(on_result["ok"] == true, "A ON failed: {on_result}");
        assert!(off_result["ok"] == true, "B OFF failed: {off_result}");
        assert_ne!(on.pid, off.pid);
        assert_eq!(on_result["pid"], on.pid);
        assert_eq!(off_result["pid"], off.pid);
        assert_trace_mutual_exclusion(&trace);
        let entries = trace_entries(&trace);
        let last_role = entries
            .iter()
            .rev()
            .find(|(kind, _, _, _)| kind == "ACQUIRE")
            .expect("acquire in trace")
            .2
            .clone();
        let settings = read_json(&data, "settings.json");
        let features = read_json(&data, "features.json");
        if last_role == "lower_ping_on" {
            assert_eq!(
                settings["LowerPingEnabled"], true,
                "iter {iteration}: {settings}"
            );
            assert_eq!(
                features["network_path_engine"], true,
                "iter {iteration}: {features}"
            );
            assert_eq!(on_result["lowerPingEnabled"], true);
            assert_eq!(on_result["networkPathEngine"], true);
        } else {
            assert_eq!(last_role, "lower_ping_off");
            assert_eq!(
                settings["LowerPingEnabled"], false,
                "iter {iteration}: {settings}"
            );
            // OFF never writes features; ON ran first and set the engine flag.
            assert_eq!(
                features["network_path_engine"], true,
                "iter {iteration}: {features}"
            );
            assert_eq!(off_result["lowerPingEnabled"], false);
        }
        let last_result = if last_role == "lower_ping_on" {
            &on_result
        } else {
            &off_result
        };
        assert_eq!(
            last_result["lowerPingEnabled"].as_bool(),
            settings["LowerPingEnabled"].as_bool(),
            "last transaction result must match persisted LowerPingEnabled"
        );
        assert_eq!(
            last_result["networkPathEngine"].as_bool(),
            features["network_path_engine"].as_bool(),
            "last transaction result must match persisted network_path_engine"
        );
        assert_eq!(settings["GameGuardEnabled"], true);
        assert_eq!(settings["SoundVolume"], 0.4);
        assert_eq!(settings["UnknownFutureKey"], 7);
        assert_eq!(settings["Nested"]["keep"], true);
        assert_eq!(features["UnknownFeatureKey"], "keep");
        assert_eq!(features["cinematic_mode"], false);
        assert_eq!(features["use_tauri_launcher"], true);
        cleanup(&base);
    }
}

#[test]
fn cross_process_on_vs_unrelated_feature_update_preserves_both() {
    let _serial = lock_serial();
    for iteration in 0..5 {
        let (base, data, trace) = setup(&format!("b-{iteration}"));
        let mut on = spawn_child("A-on", "lower_ping_on", &data, &trace, &[]);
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
        on.send_go();
        feature.send_go();
        let on_result = on.result();
        let feature_result = feature.result();
        assert_eq!(on.wait_exit(), Some(0), "A exit: {on_result}");
        assert_eq!(feature.wait_exit(), Some(0), "B exit: {feature_result}");
        assert!(on_result["ok"] == true, "A ON failed: {on_result}");
        assert!(
            feature_result["ok"] == true,
            "B feature failed: {feature_result}"
        );
        assert_ne!(on.pid, feature.pid);
        assert_trace_mutual_exclusion(&trace);
        let settings = read_json(&data, "settings.json");
        let features = read_json(&data, "features.json");
        assert_eq!(settings["LowerPingEnabled"], true, "iter {iteration}");
        assert_eq!(features["network_path_engine"], true, "iter {iteration}");
        assert_eq!(
            features["cinematic_mode"], true,
            "unrelated feature update survives"
        );
        assert_eq!(features["UnknownFeatureKey"], "keep");
        assert_eq!(features["use_tauri_launcher"], true);
        assert_eq!(features["guard_controls"], true);
        assert_eq!(settings["UnknownFutureKey"], 7);
        assert_eq!(settings["GameGuardEnabled"], true);
        cleanup(&base);
    }
}

#[test]
fn cross_process_on_vs_unrelated_settings_update_preserves_both() {
    let _serial = lock_serial();
    for iteration in 0..5 {
        let (base, data, trace) = setup(&format!("c-{iteration}"));
        let mut on = spawn_child("A-on", "lower_ping_on", &data, &trace, &[]);
        let mut settings_upd = spawn_child(
            "B-settings",
            "settings_field",
            &data,
            &trace,
            &[
                ("RADIAL_TX_FIELD", "soundVolume"),
                ("RADIAL_TX_VALUE", "0.77"),
            ],
        );
        on.send_go();
        settings_upd.send_go();
        let on_result = on.result();
        let settings_result = settings_upd.result();
        assert_eq!(on.wait_exit(), Some(0), "A exit: {on_result}");
        assert_eq!(
            settings_upd.wait_exit(),
            Some(0),
            "B exit: {settings_result}"
        );
        assert!(on_result["ok"] == true, "A ON failed: {on_result}");
        assert!(
            settings_result["ok"] == true,
            "B settings failed: {settings_result}"
        );
        assert_ne!(on.pid, settings_upd.pid);
        assert_trace_mutual_exclusion(&trace);
        let settings = read_json(&data, "settings.json");
        let features = read_json(&data, "features.json");
        assert_eq!(settings["LowerPingEnabled"], true, "iter {iteration}");
        assert_eq!(features["network_path_engine"], true, "iter {iteration}");
        let volume = settings["SoundVolume"].as_f64().expect("SoundVolume");
        assert!(
            (volume - 0.77).abs() < 0.001,
            "stale snapshot overwrote soundVolume: {settings}"
        );
        assert_eq!(settings["SoundsEnabled"], true);
        assert_eq!(settings["GameGuardEnabled"], true);
        assert_eq!(settings["UnknownFutureKey"], 7);
        assert_eq!(settings["Nested"]["keep"], true);
        assert_eq!(features["UnknownFeatureKey"], "keep");
        assert_eq!(features["cinematic_mode"], false);
        cleanup(&base);
    }
}
