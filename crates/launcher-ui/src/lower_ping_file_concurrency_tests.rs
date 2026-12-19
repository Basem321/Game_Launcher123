use super::*;
use crate::settings_tx::lock_settings_transaction;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn test_dir(label: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui")
        .join(format!(
            "lower-ping-file-concurrency-{label}-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn file_store(dir: &Path) -> FileStore {
    FileStore {
        data_dir: dir.to_path_buf(),
        features_path: dir.join("features.json"),
    }
}

#[test]
fn parallel_lower_ping_on_and_unrelated_file_updates_preserve_all() {
    for _ in 0..6 {
        let dir = test_dir("files");
        let features_path = dir.join("features.json");
        fs::write(
            dir.join("settings.json"),
            r#"{"SoundsEnabled":true,"SoundVolume":0.4,"GameGuardEnabled":true,"UnknownFutureKey":7}"#,
        )
        .unwrap();
        fs::write(
            &features_path,
            r#"{"network_path_engine":false,"cinematic_mode":false,"UnknownFeatureKey":"keep"}"#,
        )
        .unwrap();
        let mut stale_settings = LauncherSettings::load(&dir);
        stale_settings.sound_volume = 0.91;
        let mut stale_features = FeaturesConfig::load_from(&features_path);
        stale_features.cinematic_mode = true;
        let barrier = Arc::new(Barrier::new(4));
        let t1 = {
            let dir = dir.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                let mut store = file_store(&dir);
                update_lower_ping_in(&mut store, true).map(|_| ())
            })
        };
        let t2 = {
            let dir = dir.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                stale_settings
                    .save_fields(&dir, &["soundVolume".to_owned()])
                    .map(|_| ())
            })
        };
        let t3 = {
            let path = features_path.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                stale_features
                    .save_fields_to(&path, &["cinematic_mode".to_owned()])
                    .map(|_| ())
            })
        };
        barrier.wait();
        t1.join().unwrap().unwrap();
        t2.join().unwrap().unwrap();
        t3.join().unwrap().unwrap();
        let loaded_settings = LauncherSettings::load(&dir);
        let loaded_features = FeaturesConfig::load_from(&features_path);
        assert!(loaded_settings.lower_ping_enabled);
        assert!((loaded_settings.sound_volume - 0.91).abs() < 0.001);
        assert!(loaded_settings.game_guard_enabled);
        assert!(loaded_features.network_path_engine);
        assert!(loaded_features.cinematic_mode);
        let raw_settings: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
        let raw_features: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&features_path).unwrap()).unwrap();
        assert_eq!(raw_settings["UnknownFutureKey"], 7);
        assert_eq!(raw_features["UnknownFeatureKey"], "keep");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn simultaneous_requests_converge_to_consistent_persisted_state() {
    let dir = test_dir("simultaneous");
    fs::write(
        dir.join("settings.json"),
        r#"{"SoundsEnabled":true,"GameGuardEnabled":true,"UnknownFutureKey":7}"#,
    )
    .unwrap();
    fs::write(
        dir.join("features.json"),
        r#"{"network_path_engine":false,"cinematic_mode":true,"UnknownFeatureKey":"keep"}"#,
    )
    .unwrap();
    for (requested, expect_engine) in [(true, true), (false, true)] {
        let barrier = Arc::new(Barrier::new(5));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let dir = dir.clone();
            let barrier = barrier.clone();
            handles.push(thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                let mut store = file_store(&dir);
                update_lower_ping_in(&mut store, requested).map(|_| ())
            }));
        }
        barrier.wait();
        for handle in handles {
            handle.join().unwrap().unwrap();
        }
        let mut store = file_store(&dir);
        let settings = store.load_settings();
        let features = store.load_features();
        assert_eq!(settings.lower_ping_enabled, requested);
        assert_eq!(features.network_path_engine, expect_engine);
        assert!(settings.game_guard_enabled && features.cinematic_mode);
    }
    let raw_settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
    let raw_features: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("features.json")).unwrap()).unwrap();
    assert_eq!(raw_settings["UnknownFutureKey"], 7);
    assert_eq!(raw_features["UnknownFeatureKey"], "keep");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn restart_after_partial_on_is_detectable_and_recovers_without_data_loss() {
    let dir = test_dir("restart-partial");
    fs::write(
        dir.join("settings.json"),
        r#"{"LowerPingEnabled":true,"GameGuardEnabled":true,"SoundVolume":0.6,"UnknownFutureKey":7}"#,
    )
    .unwrap();
    fs::write(
        dir.join("features.json"),
        r#"{"network_path_engine":false,"cinematic_mode":true,"UnknownFeatureKey":"keep"}"#,
    )
    .unwrap();
    let mut store = file_store(&dir);
    assert!(
        store.load_settings().lower_ping_enabled && !store.load_features().network_path_engine,
        "restart must expose the partial ON as degraded, not assume it committed"
    );
    let _guard = lock_settings_transaction().unwrap();
    let off = update_lower_ping_in(&mut store, false).unwrap();
    assert!(!off.lower_ping_enabled && !off.network_path_engine);
    let on = update_lower_ping_in(&mut store, true).unwrap();
    assert!(on.lower_ping_enabled && on.network_path_engine);
    assert!(on.settings.game_guard_enabled && on.features.cinematic_mode);
    let raw_settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
    let raw_features: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("features.json")).unwrap()).unwrap();
    assert_eq!(raw_settings["UnknownFutureKey"], 7);
    assert_eq!(raw_features["UnknownFeatureKey"], "keep");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn on_off_interleaving_with_reload_never_observes_contradictory_state() {
    let dir = test_dir("reload");
    fs::write(
        dir.join("settings.json"),
        r#"{"GameGuardEnabled":true,"UnknownFutureKey":7}"#,
    )
    .unwrap();
    fs::write(
        dir.join("features.json"),
        r#"{"cinematic_mode":true,"UnknownFeatureKey":"keep"}"#,
    )
    .unwrap();
    for _ in 0..4 {
        let writer_dir = dir.clone();
        let writer = thread::spawn(move || {
            for enabled in [true, false, true, false] {
                let _guard = lock_settings_transaction().unwrap();
                let mut store = file_store(&writer_dir);
                update_lower_ping_in(&mut store, enabled).unwrap();
            }
        });
        let reader_dir = dir.clone();
        let reader = thread::spawn(move || {
            for _ in 0..4 {
                let _guard = lock_settings_transaction().unwrap();
                let mut store = file_store(&reader_dir);
                let settings = store.load_settings();
                let features = store.load_features();
                assert!(
                    !settings.lower_ping_enabled || features.network_path_engine,
                    "committed state must never be contradictory"
                );
            }
        });
        writer.join().unwrap();
        reader.join().unwrap();
    }
    let raw_settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
    let raw_features: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("features.json")).unwrap()).unwrap();
    assert_eq!(raw_settings["UnknownFutureKey"], 7);
    assert_eq!(raw_features["UnknownFeatureKey"], "keep");
    let _ = fs::remove_dir_all(&dir);
}
