use crate::features::FeaturesConfig;
use crate::launcher_settings::LauncherSettings;
use crate::settings_tx::{
    lock_settings_transaction, lock_settings_transaction_at_dir, settings_transaction_mutex_name,
};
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
            "settings-concurrency-{label}-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn parallel_independent_feature_updates_do_not_lose_each_other() {
    for _ in 0..8 {
        let dir = test_dir("features");
        let path = dir.join("features.json");
        fs::write(
            &path,
            r#"{"network_path_engine":false,"cinematic_mode":false,"UnknownFeatureKey":"keep"}"#,
        )
        .unwrap();
        let mut enable_engine = FeaturesConfig::load_from(&path);
        enable_engine.network_path_engine = true;
        let mut enable_cinematic = FeaturesConfig::load_from(&path);
        enable_cinematic.cinematic_mode = true;
        let barrier = Arc::new(Barrier::new(3));
        let first = {
            let path = path.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                enable_engine
                    .save_fields_to(&path, &["network_path_engine".to_owned()])
                    .map(|_| ())
            })
        };
        let second = {
            let path = path.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                enable_cinematic
                    .save_fields_to(&path, &["cinematic_mode".to_owned()])
                    .map(|_| ())
            })
        };
        barrier.wait();
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
        let loaded = FeaturesConfig::load_from(&path);
        assert!(loaded.network_path_engine, "engine update preserved");
        assert!(loaded.cinematic_mode, "unrelated feature update preserved");
        assert!(loaded.use_tauri_launcher && loaded.guard_controls);
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["UnknownFeatureKey"], "keep");
        cleanup(&dir);
    }
}

#[test]
fn parallel_settings_field_updates_do_not_lose_each_other() {
    for _ in 0..8 {
        let dir = test_dir("settings");
        let path = dir.join("settings.json");
        fs::write(
            &path,
            r#"{"SoundVolume":0.4,"DisplayMode":"wheel","UnknownFutureKey":7}"#,
        )
        .unwrap();
        let mut change_volume = LauncherSettings::load(&dir);
        change_volume.sound_volume = 0.88;
        let mut change_mode = LauncherSettings::load(&dir);
        change_mode.display_mode = "cards".to_owned();
        let barrier = Arc::new(Barrier::new(3));
        let first = {
            let dir = dir.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                change_volume
                    .save_fields(&dir, &["soundVolume".to_owned()])
                    .map(|_| ())
            })
        };
        let second = {
            let dir = dir.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                change_mode
                    .save_fields(&dir, &["displayMode".to_owned()])
                    .map(|_| ())
            })
        };
        barrier.wait();
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
        let loaded = LauncherSettings::load(&dir);
        assert!((loaded.sound_volume - 0.88).abs() < 0.001);
        assert_eq!(loaded.display_mode, "cards");
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["UnknownFutureKey"], 7);
        cleanup(&dir);
    }
}

#[test]
fn transaction_mutex_name_is_stable_equivalent_and_data_dir_specific() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-ui")
        .join(format!(
            "settings-tx-name-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
    let _ = fs::remove_dir_all(&base);
    let dir_a = base.join("profile-a");
    let dir_b = base.join("profile-b");
    fs::create_dir_all(dir_a.join("sub")).unwrap();
    fs::create_dir_all(&dir_b).unwrap();
    let canonical = settings_transaction_mutex_name(&dir_a);
    assert!(
        canonical.starts_with("Local\\RadialLauncher.SettingsTx."),
        "{canonical}"
    );
    assert!(canonical.len() < 260, "named mutex name too long");
    let alias_dotdot = dir_a.join("sub").join("..");
    let alias_forward = PathBuf::from(format!("{}/", dir_a.to_string_lossy().replace('\\', "/")));
    let alias_upper = PathBuf::from(dir_a.to_string_lossy().to_uppercase());
    for alias in [&alias_dotdot, &alias_forward, &alias_upper] {
        assert_eq!(
            settings_transaction_mutex_name(alias),
            canonical,
            "alias {alias:?} must map to the same mutex"
        );
    }
    assert_ne!(
        canonical,
        settings_transaction_mutex_name(&dir_b),
        "independent data directories need distinct mutexes"
    );
    cleanup(&base);
}

#[test]
fn transaction_lock_times_out_when_held_and_recovers_after_release() {
    let dir = test_dir("tx-timeout");
    let (acquired_tx, acquired_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let holder_dir = dir.clone();
    let holder = thread::spawn(move || {
        let _guard = lock_settings_transaction_at_dir(&holder_dir, 5_000).unwrap();
        acquired_tx.send(()).unwrap();
        let _ = release_rx.recv();
    });
    acquired_rx.recv().unwrap();
    let error = match lock_settings_transaction_at_dir(&dir, 80) {
        Ok(_) => panic!("lock must not be granted while another thread holds it"),
        Err(error) => error,
    };
    assert!(error.contains("busy or locked"), "{error}");
    release_tx.send(()).unwrap();
    holder.join().unwrap();
    let guard = lock_settings_transaction_at_dir(&dir, 5_000).unwrap();
    drop(guard);
    cleanup(&dir);
}
