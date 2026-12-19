use super::*;

#[derive(Default)]
struct FaultStore {
    settings: LauncherSettings,
    features: FeaturesConfig,
    settings_writes: usize,
    settings_fail_on: Option<usize>,
    settings_apply_then_fail_on: Option<usize>,
    settings_ignore_on: Option<usize>,
    features_writes: usize,
    features_fail: Option<String>,
    features_ignore: bool,
    stop_calls: usize,
    stop_fail: Option<String>,
}

impl LowerPingStore for FaultStore {
    fn load_settings(&mut self) -> LauncherSettings {
        self.settings.clone()
    }

    fn save_settings_lower_ping(&mut self, enabled: bool) -> Result<(), String> {
        self.settings_writes += 1;
        if self.settings_fail_on == Some(self.settings_writes) {
            return Err("simulated settings disk failure".to_owned());
        }
        if self.settings_apply_then_fail_on == Some(self.settings_writes) {
            self.settings.lower_ping_enabled = enabled;
            return Err("simulated post-write verification failure".to_owned());
        }
        if self.settings_ignore_on == Some(self.settings_writes) {
            return Ok(());
        }
        self.settings.lower_ping_enabled = enabled;
        Ok(())
    }

    fn load_features(&mut self) -> FeaturesConfig {
        self.features.clone()
    }

    fn save_features_network_path(&mut self, enabled: bool) -> Result<(), String> {
        self.features_writes += 1;
        if let Some(error) = &self.features_fail {
            return Err(error.clone());
        }
        if !self.features_ignore {
            self.features.network_path_engine = enabled;
        }
        Ok(())
    }

    fn stop_simulation(&mut self) -> Result<(), String> {
        self.stop_calls += 1;
        match &self.stop_fail {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }
}

fn prefs(lower_ping: bool, game_guard: bool) -> LauncherSettings {
    LauncherSettings {
        lower_ping_enabled: lower_ping,
        game_guard_enabled: game_guard,
        sound_volume: 0.42,
        media_proxy_url: "https://proxy.invalid".to_owned(),
        display_mode: "cards".to_owned(),
        ..Default::default()
    }
}

fn flags(network_path_engine: bool) -> FeaturesConfig {
    FeaturesConfig {
        network_path_engine,
        images_per_slice: true,
        cinematic_mode: true,
        global_hotkey: Some("Ctrl+Shift+L".to_owned()),
        ..Default::default()
    }
}

fn store(settings: LauncherSettings, features: FeaturesConfig) -> FaultStore {
    FaultStore {
        settings,
        features,
        ..Default::default()
    }
}

#[test]
fn both_updates_succeed_and_return_authoritative_preserved_state() {
    let mut s = store(prefs(false, true), flags(false));
    let state = update_lower_ping_in(&mut s, true).unwrap();
    assert!(state.lower_ping_enabled && state.network_path_engine);
    assert_eq!(state.settings, prefs(true, true));
    assert_eq!(state.features, flags(true));
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (1, 1, 0)
    );
    let json = serde_json::to_value(&state).unwrap();
    assert_eq!(json["lowerPingEnabled"], true);
    assert_eq!(json["networkPathEngine"], true);
    assert_eq!(json["settings"]["gameGuardEnabled"], true);
    assert_eq!(json["features"]["network_path_engine"], true);
}

#[test]
fn off_persists_false_without_touching_features_guard_or_routes() {
    let mut s = store(prefs(true, true), flags(false));
    let state = update_lower_ping_in(&mut s, false).unwrap();
    assert!(!state.lower_ping_enabled && !state.network_path_engine);
    assert_eq!(state.settings, prefs(false, true));
    assert_eq!(state.features, flags(false));
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (1, 0, 1)
    );
}

#[test]
fn first_update_failure_writes_no_features_and_keeps_previous_state() {
    let mut s = store(prefs(false, false), flags(false));
    s.settings_fail_on = Some(1);
    let error = update_lower_ping_in(&mut s, true).unwrap_err();
    assert!(error.contains("Could not save LowerPingEnabled"), "{error}");
    assert!(error.contains("No feature changes were written"), "{error}");
    assert_eq!(s.settings, prefs(false, false));
    assert_eq!(s.features, flags(false));
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (1, 0, 0)
    );
}

#[test]
fn ambiguous_first_write_failure_rolls_back_only_lower_ping_and_writes_no_features() {
    let mut s = store(prefs(false, false), flags(false));
    s.settings_apply_then_fail_on = Some(1);
    let error = update_lower_ping_in(&mut s, true).unwrap_err();
    assert!(
        error
            .contains("Could not save LowerPingEnabled: simulated post-write verification failure"),
        "{error}"
    );
    assert!(
        error.contains("Feature changes were not written"),
        "{error}"
    );
    assert!(error.contains("Rolled back LowerPingEnabled"), "{error}");
    assert!(error.contains("previous saved value (Off)"), "{error}");
    assert!(!s.settings.lower_ping_enabled);
    assert_eq!(s.settings, prefs(false, false));
    assert_eq!(s.features, flags(false));
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (2, 0, 0)
    );
}

#[test]
fn off_save_failure_keeps_previous_state_and_does_not_stop() {
    let mut s = store(prefs(true, false), flags(true));
    s.settings_fail_on = Some(1);
    let error = update_lower_ping_in(&mut s, false).unwrap_err();
    assert!(error.contains("Could not save LowerPingEnabled"), "{error}");
    assert!(s.settings.lower_ping_enabled);
    assert_eq!(s.features, flags(true));
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (1, 0, 0)
    );
}

#[test]
fn second_update_failure_rolls_back_first_write_and_reports_it() {
    let mut s = store(prefs(false, true), flags(false));
    s.features_fail = Some("simulated features disk failure".to_owned());
    let error = update_lower_ping_in(&mut s, true).unwrap_err();
    assert!(
        error.contains("Could not save network_path_engine"),
        "{error}"
    );
    assert!(error.contains("simulated features disk failure"), "{error}");
    assert!(error.contains("Rolled back LowerPingEnabled"), "{error}");
    assert!(error.contains("previous saved value (Off)"), "{error}");
    assert_eq!(s.settings, prefs(false, true));
    assert_eq!(s.features, flags(false));
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (2, 1, 0)
    );
}

#[test]
fn second_update_failure_reports_both_errors_when_rollback_also_fails() {
    let mut s = store(prefs(false, false), flags(false));
    s.settings_fail_on = Some(2);
    s.features_fail = Some("features locked".to_owned());
    let error = update_lower_ping_in(&mut s, true).unwrap_err();
    assert!(
        error.contains("Could not save network_path_engine: features locked"),
        "{error}"
    );
    assert!(
        error.contains("Rollback of LowerPingEnabled also failed"),
        "{error}"
    );
    assert!(error.contains("simulated settings disk failure"), "{error}");
    assert!(
        error.contains("may be inconsistent; reload required"),
        "{error}"
    );
    assert!(
        s.settings.lower_ping_enabled,
        "partial write remains visible"
    );
    assert!(!s.features.network_path_engine);
}

#[test]
fn rollback_write_that_reports_ok_is_verified_by_read_back() {
    let mut s = store(prefs(false, false), flags(false));
    s.settings_ignore_on = Some(2);
    s.features_fail = Some("features unavailable".to_owned());
    let error = update_lower_ping_in(&mut s, true).unwrap_err();
    assert!(error.contains("could not be verified"), "{error}");
    assert!(
        error.contains("authoritative LowerPingEnabled is true; expected false"),
        "{error}"
    );
    assert!(
        error.contains("may be inconsistent; reload required"),
        "{error}"
    );
    assert!(s.settings.lower_ping_enabled);
}

#[test]
fn unverified_feature_write_rolls_back_settings_and_reports_skip_of_confidence() {
    let mut s = store(prefs(false, false), flags(false));
    s.features_ignore = true;
    let error = update_lower_ping_in(&mut s, true).unwrap_err();
    assert!(
        error.contains("saved network_path_engine=true could not be verified"),
        "{error}"
    );
    assert!(error.contains("Rolled back LowerPingEnabled"), "{error}");
    assert!(
        !s.settings.lower_ping_enabled,
        "first write restored after unverified second"
    );
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (2, 1, 0)
    );
}

#[test]
fn off_stop_failure_reports_saved_off_without_rolling_back_persistence() {
    let mut s = store(prefs(true, true), flags(true));
    s.stop_fail = Some("pipe unavailable".to_owned());
    let error = update_lower_ping_in(&mut s, false).unwrap_err();
    assert!(error.contains("was saved Off"), "{error}");
    assert!(
        error.contains("stopping the loopback simulation failed: pipe unavailable"),
        "{error}"
    );
    assert!(error.contains("Stop simulation"), "{error}");
    assert!(!s.settings.lower_ping_enabled);
    assert_eq!(s.features, flags(true));
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (1, 0, 1)
    );
}

#[test]
fn repeated_on_off_requests_never_create_contradictory_state() {
    let mut s = store(prefs(false, false), flags(false));
    for enabled in [true, true, false, true, false] {
        let state = update_lower_ping_in(&mut s, enabled).unwrap();
        assert_eq!(state.lower_ping_enabled, enabled);
        assert!(
            state.network_path_engine,
            "ON enables; OFF preserves the engine flag"
        );
        assert!(
            !state.settings.game_guard_enabled,
            "Guard remains untouched"
        );
    }
    assert_eq!(
        (s.settings_writes, s.features_writes, s.stop_calls),
        (5, 3, 2)
    );
}
