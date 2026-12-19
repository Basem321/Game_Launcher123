use super::*;
use std::fs;

fn file_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn file_store(dir: &std::path::Path) -> FileStore {
    FileStore {
        data_dir: dir.to_path_buf(),
        features_path: dir.join("features.json"),
    }
}

#[test]
fn file_store_restart_after_on_preserves_unknown_keys_and_guard_flag() {
    let dir = file_dir("lower-ping-transaction-on");
    fs::write(
        dir.join("settings.json"),
        r#"{"SoundsEnabled":true,"GameGuardEnabled":true,"UnknownFutureKey":7,"Nested":{"keep":true}}"#,
    )
    .unwrap();
    fs::write(
        dir.join("features.json"),
        r#"{"cinematic_mode":true,"UnknownFeatureKey":"keep","network_path_engine":false}"#,
    )
    .unwrap();
    let mut store = file_store(&dir);
    let state = update_lower_ping_in(&mut store, true).unwrap();
    assert!(state.lower_ping_enabled && state.network_path_engine);
    assert!(state.settings.game_guard_enabled);

    // Application restart: brand-new loads from disk see the same state.
    let mut restarted = file_store(&dir);
    let settings = restarted.load_settings();
    let features = restarted.load_features();
    assert!(settings.lower_ping_enabled && settings.game_guard_enabled);
    assert!(features.network_path_engine && features.cinematic_mode);
    let raw_settings = fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(
        raw_settings.contains("\"LowerPingEnabled\": true"),
        "{raw_settings}"
    );
    assert!(
        raw_settings.contains("\"GameGuardEnabled\": true"),
        "{raw_settings}"
    );
    assert!(
        raw_settings.contains("\"UnknownFutureKey\": 7"),
        "{raw_settings}"
    );
    assert!(raw_settings.contains("\"Nested\""), "{raw_settings}");
    let raw_features = fs::read_to_string(dir.join("features.json")).unwrap();
    let parsed_features: serde_json::Value = serde_json::from_str(&raw_features).unwrap();
    assert_eq!(
        parsed_features["network_path_engine"], true,
        "{raw_features}"
    );
    assert_eq!(
        parsed_features["UnknownFeatureKey"], "keep",
        "{raw_features}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn file_store_restart_after_off_persists_false_and_leaves_features_untouched() {
    let dir = file_dir("lower-ping-transaction-off");
    fs::write(
        dir.join("settings.json"),
        r#"{"LowerPingEnabled":true,"GameGuardEnabled":true,"UnknownFutureKey":7}"#,
    )
    .unwrap();
    fs::write(
        dir.join("features.json"),
        r#"{"network_path_engine":true,"settings_export_import":true,"UnknownFeatureKey":"keep"}"#,
    )
    .unwrap();
    let mut store = file_store(&dir);
    let state = update_lower_ping_in(&mut store, false).unwrap();
    assert!(!state.lower_ping_enabled);
    assert!(
        state.network_path_engine,
        "OFF preserves network_path_engine"
    );
    assert!(state.settings.game_guard_enabled);

    let mut restarted = file_store(&dir);
    assert!(!restarted.load_settings().lower_ping_enabled);
    assert!(restarted.load_settings().game_guard_enabled);
    assert!(restarted.load_features().network_path_engine);
    assert!(restarted.load_features().settings_export_import);
    let raw_settings = fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(
        raw_settings.contains("\"LowerPingEnabled\": false"),
        "{raw_settings}"
    );
    assert!(
        raw_settings.contains("\"UnknownFutureKey\": 7"),
        "{raw_settings}"
    );
    let raw_features = fs::read_to_string(dir.join("features.json")).unwrap();
    let parsed_features: serde_json::Value = serde_json::from_str(&raw_features).unwrap();
    assert_eq!(
        parsed_features["network_path_engine"], true,
        "{raw_features}"
    );
    assert_eq!(
        parsed_features["UnknownFeatureKey"], "keep",
        "{raw_features}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn legacy_missing_keys_load_false_and_defaults_stay_safe() {
    let dir = file_dir("lower-ping-transaction-legacy");
    fs::write(dir.join("settings.json"), r#"{"SoundsEnabled":true}"#).unwrap();
    fs::write(dir.join("features.json"), r#"{}"#).unwrap();
    let mut store = file_store(&dir);
    assert!(!store.load_settings().lower_ping_enabled);
    assert!(!store.load_features().network_path_engine);
    let off = update_lower_ping_in(&mut store, false).unwrap();
    assert!(
        !off.lower_ping_enabled && !off.network_path_engine,
        "legacy OFF does not opt in"
    );
    let on = update_lower_ping_in(&mut store, true).unwrap();
    assert!(on.lower_ping_enabled && on.network_path_engine);
    assert!(
        on.settings.sounds_enabled,
        "unrelated legacy setting preserved"
    );
    let mut restarted = file_store(&dir);
    assert!(restarted.load_settings().lower_ping_enabled);
    assert!(restarted.load_features().network_path_engine);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_settings_is_refused_without_overwriting_and_features_stay_unchanged() {
    let dir = file_dir("lower-ping-transaction-corrupt");
    let corrupt = b"{not valid json";
    fs::write(dir.join("settings.json"), corrupt).unwrap();
    fs::write(
        dir.join("features.json"),
        r#"{"network_path_engine":false}"#,
    )
    .unwrap();
    let mut store = file_store(&dir);
    let error = update_lower_ping_in(&mut store, true).unwrap_err();
    assert!(error.contains("Could not save LowerPingEnabled"), "{error}");
    assert!(error.contains("No feature changes were written"), "{error}");
    assert_eq!(fs::read(dir.join("settings.json")).unwrap(), corrupt);
    assert_eq!(
        fs::read_to_string(dir.join("features.json")).unwrap(),
        r#"{"network_path_engine":false}"#
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_features_is_preserved_and_on_rolls_back_settings() {
    let dir = file_dir("lower-ping-transaction-corrupt-features");
    fs::write(
        dir.join("settings.json"),
        r#"{"LowerPingEnabled":false,"GameGuardEnabled":true}"#,
    )
    .unwrap();
    let corrupt = b"{not valid features json";
    fs::write(dir.join("features.json"), corrupt).unwrap();
    let mut store = file_store(&dir);
    let error = update_lower_ping_in(&mut store, true).unwrap_err();
    assert!(
        error.contains("Could not save network_path_engine"),
        "{error}"
    );
    assert!(error.contains("Rolled back LowerPingEnabled"), "{error}");
    assert_eq!(fs::read(dir.join("features.json")).unwrap(), corrupt);
    let settings = LauncherSettings::load(&dir);
    assert!(!settings.lower_ping_enabled, "rolled back to previous Off");
    assert!(settings.game_guard_enabled);
    let _ = fs::remove_dir_all(&dir);
}
