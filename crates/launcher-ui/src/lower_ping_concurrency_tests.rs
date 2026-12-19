use super::*;
use crate::settings_tx::{lock_settings_transaction, try_lock_settings_transaction};
use std::sync::{mpsc, Arc, Barrier, Mutex};
use std::thread;

#[derive(Clone)]
struct Shared {
    settings: Arc<Mutex<LauncherSettings>>,
    features: Arc<Mutex<FeaturesConfig>>,
    events: Arc<Mutex<Vec<&'static str>>>,
}

impl Shared {
    fn new() -> Self {
        Self {
            settings: Arc::new(Mutex::new(LauncherSettings::default())),
            features: Arc::new(Mutex::new(FeaturesConfig::default())),
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn set_setting(&self, change: impl FnOnce(&mut LauncherSettings)) {
        change(&mut self.settings.lock().unwrap());
    }

    fn set_feature(&self, change: impl FnOnce(&mut FeaturesConfig)) {
        change(&mut self.features.lock().unwrap());
    }

    fn snapshot(&self) -> (LauncherSettings, FeaturesConfig) {
        (
            self.settings.lock().unwrap().clone(),
            self.features.lock().unwrap().clone(),
        )
    }

    fn record(&self, event: &'static str) {
        self.events.lock().unwrap().push(event);
    }
}

struct HookStore {
    shared: Shared,
    settings_writes: usize,
    fail_settings_on: Option<usize>,
    fail_features: bool,
    entered: Option<mpsc::Sender<()>>,
    release: Option<mpsc::Receiver<()>>,
}

impl HookStore {
    fn new(shared: Shared) -> Self {
        Self {
            shared,
            settings_writes: 0,
            fail_settings_on: None,
            fail_features: false,
            entered: None,
            release: None,
        }
    }
}

impl LowerPingStore for HookStore {
    fn load_settings(&mut self) -> LauncherSettings {
        self.shared.settings.lock().unwrap().clone()
    }

    fn save_settings_lower_ping(&mut self, enabled: bool) -> Result<(), String> {
        self.settings_writes += 1;
        if self.fail_settings_on == Some(self.settings_writes) {
            return Err("simulated settings disk failure".to_owned());
        }
        self.shared
            .set_setting(|settings| settings.lower_ping_enabled = enabled);
        Ok(())
    }

    fn load_features(&mut self) -> FeaturesConfig {
        self.shared.features.lock().unwrap().clone()
    }

    fn save_features_network_path(&mut self, enabled: bool) -> Result<(), String> {
        if let Some(entered) = self.entered.take() {
            let _ = entered.send(());
        }
        if let Some(release) = self.release.take() {
            let _ = release.recv();
        }
        if self.fail_features {
            return Err("simulated features disk failure".to_owned());
        }
        self.shared
            .set_feature(|features| features.network_path_engine = enabled);
        Ok(())
    }

    fn stop_simulation(&mut self) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn lower_ping_on_serializes_with_concurrent_settings_and_feature_updates() {
    let shared = Shared::new();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let mut store = HookStore::new(shared.clone());
    store.entered = Some(entered_tx);
    store.release = Some(release_rx);
    let t1 = thread::spawn(move || {
        let _guard = lock_settings_transaction().unwrap();
        update_lower_ping_in(&mut store, true)
    });
    entered_rx.recv().unwrap();
    assert!(
        try_lock_settings_transaction().is_none(),
        "Lower Ping holds the shared transaction boundary across both files"
    );
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let t2_shared = shared.clone();
    let t2 = thread::spawn(move || {
        started_tx.send(()).unwrap();
        let _guard = lock_settings_transaction().unwrap();
        t2_shared.set_setting(|settings| settings.sound_volume = 0.9);
        t2_shared.set_feature(|features| features.cinematic_mode = true);
        done_tx.send(()).unwrap();
    });
    started_rx.recv().unwrap();
    assert!(
        done_rx.try_recv().is_err(),
        "concurrent writer must wait for the Lower Ping transaction"
    );
    release_tx.send(()).unwrap();
    t1.join().unwrap().unwrap();
    t2.join().unwrap();
    let (settings, features) = shared.snapshot();
    assert!(settings.lower_ping_enabled && features.network_path_engine);
    assert!((settings.sound_volume - 0.9).abs() < 0.001);
    assert!(features.cinematic_mode);
}

#[test]
fn feature_write_failure_rolls_back_only_lower_ping_and_preserves_concurrent_mutation() {
    let shared = Shared::new();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let mut store = HookStore::new(shared.clone());
    store.fail_features = true;
    store.entered = Some(entered_tx);
    store.release = Some(release_rx);
    let t = thread::spawn(move || {
        let _guard = lock_settings_transaction().unwrap();
        update_lower_ping_in(&mut store, true)
    });
    entered_rx.recv().unwrap();
    // An external writer bypassing the coordinator mutates unrelated fields.
    shared.set_setting(|settings| {
        settings.sound_volume = 0.9;
        settings.game_guard_enabled = true;
    });
    shared.set_feature(|features| features.cinematic_mode = true);
    release_tx.send(()).unwrap();
    let error = t.join().unwrap().unwrap_err();
    assert!(error.contains("Rolled back LowerPingEnabled"), "{error}");
    assert!(
        error.contains("unrelated settings were left untouched"),
        "{error}"
    );
    let (settings, features) = shared.snapshot();
    assert!(!settings.lower_ping_enabled);
    assert!((settings.sound_volume - 0.9).abs() < 0.001);
    assert!(settings.game_guard_enabled);
    assert!(features.cinematic_mode);
    assert!(!features.network_path_engine);
}

#[test]
fn failed_rollback_reports_inconsistent_state_and_recovers_after_later_updates() {
    let shared = Shared::new();
    let mut failing = HookStore::new(shared.clone());
    failing.fail_features = true;
    failing.fail_settings_on = Some(2);
    let error = {
        let _guard = lock_settings_transaction().unwrap();
        update_lower_ping_in(&mut failing, true).unwrap_err()
    };
    assert!(
        error.contains("Rollback of LowerPingEnabled also failed"),
        "{error}"
    );
    assert!(
        error.contains("may be inconsistent; reload required"),
        "{error}"
    );
    let (settings, features) = shared.snapshot();
    assert!(settings.lower_ping_enabled && !features.network_path_engine);
    {
        let _guard = lock_settings_transaction().unwrap();
        shared.set_setting(|settings| settings.sound_volume = 0.8);
        shared.set_feature(|features| features.cinematic_mode = true);
    }
    let mut store = HookStore::new(shared.clone());
    let recovered = {
        let _guard = lock_settings_transaction().unwrap();
        update_lower_ping_in(&mut store, false).unwrap()
    };
    assert!(!recovered.lower_ping_enabled);
    assert!(!recovered.network_path_engine);
    assert!((recovered.settings.sound_volume - 0.8).abs() < 0.001);
    assert!(recovered.features.cinematic_mode);
}

#[test]
fn concurrent_on_and_off_requests_are_serialized_without_partial_state() {
    for _ in 0..12 {
        let shared = Shared::new();
        let barrier = Arc::new(Barrier::new(3));
        let mut handles = Vec::new();
        for enabled in [true, false] {
            let shared = shared.clone();
            let barrier = barrier.clone();
            handles.push(thread::spawn(move || {
                barrier.wait();
                let _guard = lock_settings_transaction().unwrap();
                shared.record(if enabled { "on" } else { "off" });
                let mut store = HookStore::new(shared.clone());
                update_lower_ping_in(&mut store, enabled).map(|_| ())
            }));
        }
        barrier.wait();
        for handle in handles {
            handle.join().unwrap().unwrap();
        }
        let (settings, features) = shared.snapshot();
        let events = shared.events.lock().unwrap().clone();
        assert_eq!(events.len(), 2);
        assert_eq!(settings.lower_ping_enabled, events[1] == "on");
        assert!(
            features.network_path_engine,
            "ON ran and OFF preserves engine"
        );
    }
}
