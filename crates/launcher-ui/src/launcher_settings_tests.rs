use super::*;
use crate::audio::SoundCategory;
use std::path::PathBuf;

fn test_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn category_volumes_round_trip_and_multiply_master() {
    let dir = test_dir("audio-settings");
    fs::write(
        dir.join("settings.json"),
        r#"{"SoundsEnabled":true,"SoundVolume":0.5,"Muted":false,"UiVolume":0.8,"WheelVolume":0.6,"GameVolume":0.4,"NotificationVolume":2.0,"StartupSoundEnabled":false,"UnknownFutureKey":7}"#,
    )
    .unwrap();
    let loaded = LauncherSettings::load(&dir);
    assert!((loaded.category_volume(SoundCategory::Ui) - 0.4).abs() < 0.001);
    assert!((loaded.category_volume(SoundCategory::Wheel) - 0.3).abs() < 0.001);
    assert!((loaded.category_volume(SoundCategory::Game) - 0.2).abs() < 0.001);
    // Out-of-range stored values clamp to 1.0.
    assert!((loaded.category_volume(SoundCategory::Notification) - 0.5).abs() < 0.001);
    assert!(!loaded.startup_sound_enabled);
    assert!(loaded.sounds_audible());

    let mut muted = loaded.clone();
    muted.muted = true;
    assert!(!muted.sounds_audible());
    muted.save(&dir).unwrap();
    let raw = fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(
        raw.contains("\"UnknownFutureKey\": 7"),
        "unknown keys are preserved: {raw}"
    );
    assert!(raw.contains("\"WheelVolume\": 0.6"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn display_mode_defaults_to_wheel_and_round_trips_cards() {
    let dir = test_dir("display-mode");
    // Legacy file without DisplayMode loads as wheel.
    fs::write(dir.join("settings.json"), r#"{"SoundsEnabled":true}"#).unwrap();
    assert_eq!(LauncherSettings::load(&dir).display_mode, "wheel");
    // Unknown stored values normalize to wheel instead of breaking.
    fs::write(dir.join("settings.json"), r#"{"DisplayMode":"grid"}"#).unwrap();
    assert_eq!(LauncherSettings::load(&dir).display_mode, "wheel");

    let cards = LauncherSettings {
        display_mode: "cards".to_owned(),
        ..Default::default()
    };
    cards.save(&dir).unwrap();
    assert_eq!(LauncherSettings::load(&dir).display_mode, "cards");
    let raw = fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(
        raw.contains("\"DisplayMode\": \"cards\""),
        "saved mode: {raw}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn lower_ping_defaults_off_and_preserves_legacy_and_unknown_keys() {
    assert!(!LauncherSettings::default().lower_ping_enabled);
    assert!(!LauncherSettings::default().game_guard_enabled);
    let dir = test_dir("lower-ping-settings");
    // Missing/legacy files load Lower the Ping! off without changing Guard.
    fs::write(dir.join("settings.json"), r#"{"SoundsEnabled":true}"#).unwrap();
    let legacy = LauncherSettings::load(&dir);
    assert!(!legacy.lower_ping_enabled);
    assert!(!legacy.game_guard_enabled);

    // Existing GameGuardEnabled and unknown keys stay intact.
    fs::write(
        dir.join("settings.json"),
        r#"{"GameGuardEnabled":true,"UnknownFutureKey":7,"Nested":{"keep":true}}"#,
    )
    .unwrap();
    let loaded = LauncherSettings::load(&dir);
    assert!(!loaded.lower_ping_enabled);
    assert!(loaded.game_guard_enabled);
    let mut saved = loaded.clone();
    saved.lower_ping_enabled = true;
    saved.save(&dir).unwrap();
    let raw = fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(raw.contains("\"LowerPingEnabled\": true"), "raw: {raw}");
    assert!(raw.contains("\"GameGuardEnabled\": true"), "raw: {raw}");
    assert!(raw.contains("\"UnknownFutureKey\": 7"), "raw: {raw}");
    assert!(raw.contains("\"Nested\""), "raw: {raw}");
    let loaded = LauncherSettings::load(&dir);
    assert!(loaded.lower_ping_enabled);
    assert!(loaded.game_guard_enabled);

    // True and false round-trip through the LowerPingEnabled disk key.
    let mut off = loaded.clone();
    off.lower_ping_enabled = false;
    off.save(&dir).unwrap();
    let raw = fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(raw.contains("\"LowerPingEnabled\": false"), "raw: {raw}");
    assert!(!LauncherSettings::load(&dir).lower_ping_enabled);
    assert!(LauncherSettings::load(&dir).game_guard_enabled);

    // IPC/UI camelCase payload exposes lowerPingEnabled.
    let json = serde_json::to_value(LauncherSettings::default()).unwrap();
    assert_eq!(json.get("lowerPingEnabled"), Some(&Value::Bool(false)));
    assert_eq!(json.get("gameGuardEnabled"), Some(&Value::Bool(false)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_settings_file_is_refused_and_not_overwritten() {
    let dir = test_dir("lower-ping-corrupt");
    fs::write(dir.join("settings.json"), b"{not valid json").unwrap();
    assert!(!LauncherSettings::load(&dir).lower_ping_enabled);
    let settings = LauncherSettings {
        lower_ping_enabled: true,
        ..Default::default()
    };
    assert!(settings.save(&dir).is_err());
    assert_eq!(
        fs::read(dir.join("settings.json")).unwrap(),
        b"{not valid json"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cinematic_effects_defaults_on_and_round_trips() {
    assert!(LauncherSettings::default().cinematic_effects);
    let dir = test_dir("cinematic-effects");
    fs::write(
        dir.join("settings.json"),
        r#"{"SoundsEnabled":true,"UnknownFutureKey":9}"#,
    )
    .unwrap();
    let legacy = LauncherSettings::load(&dir);
    assert!(
        legacy.cinematic_effects,
        "legacy files default CinematicEffects on"
    );

    let mut off = legacy;
    off.cinematic_effects = false;
    off.save_fields(&dir, &["cinematicEffects".to_owned()])
        .unwrap();
    let raw = fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(raw.contains("\"CinematicEffects\": false"), "raw: {raw}");
    assert!(raw.contains("\"UnknownFutureKey\": 9"), "raw: {raw}");
    assert!(!LauncherSettings::load(&dir).cinematic_effects);

    let json = serde_json::to_value(LauncherSettings::default()).unwrap();
    assert_eq!(json.get("cinematicEffects"), Some(&Value::Bool(true)));
    assert_eq!(
        json.get("visualEffects"),
        Some(&Value::String("full".to_owned()))
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn visual_effects_normalizes_and_round_trips() {
    let dir = test_dir("visual-effects");
    fs::write(dir.join("settings.json"), r#"{"VisualEffects":"SUBTLE"}"#).unwrap();
    assert_eq!(LauncherSettings::load(&dir).visual_effects, "subtle");
    fs::write(dir.join("settings.json"), r#"{"VisualEffects":"extreme"}"#).unwrap();
    assert_eq!(LauncherSettings::load(&dir).visual_effects, "full");
    fs::write(
        dir.join("settings.json"),
        r#"{"CinematicEffects":false}"#,
    )
    .unwrap();
    assert_eq!(LauncherSettings::load(&dir).visual_effects, "off");
    let mut saved = LauncherSettings::load(&dir);
    saved.visual_effects = "subtle".to_owned();
    saved
        .save_fields(&dir, &["visualEffects".to_owned()])
        .unwrap();
    assert_eq!(LauncherSettings::load(&dir).visual_effects, "subtle");
    let _ = fs::remove_dir_all(&dir);
}
