use super::GuardEngine;
use crate::config::ServiceConfig;
use crate::paths::GuardPaths;
use radial_core::guard::{Catalog, GuardProfiles};
use radial_ipc::Response;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn status_reports_profile_targets_outside_catalog() {
    let mut profiles = GuardProfiles::default();
    profiles
        .profiles
        .get_mut("balanced")
        .unwrap()
        .services
        .push("DoSvc".into());
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!("radial-guard-status-{nonce}"));
    fs::create_dir_all(&dir).unwrap();
    let engine = GuardEngine {
        paths: GuardPaths {
            data_dir: dir.clone(),
            config_file: dir.join("config.json"),
            catalog_file: dir.join("catalog.json"),
            profiles_file: dir.join("profiles.json"),
            journal_file: dir.join("journal.json"),
            log_file: dir.join("guard-service.log"),
            tuning_gate_file: dir.join("tuning_gate.json"),
            adaptive_memory_file: dir.join("adaptive_memory.json"),
            adaptive_baseline_file: dir.join("adaptive_baseline.json"),
        },
        cfg: ServiceConfig::default(),
        catalog: Catalog::default_builtin(),
        profiles,
        profiles_unreadable: false,
        profile_load_warnings: Vec::new(),
        active_journal: None,
        session_counter: 0,
        active_game_exe: Arc::new(Mutex::new(None)),
        manual_off_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        telemetry: None,
        agent_last_seen: None,
        session_started: None,
        adaptive: None,
        adaptive_warnings: Vec::new(),
        adaptive_session_started_unix_ms: 0,
        rollback_retry_not_before: None,
    };

    assert!(matches!(
        engine.status_response(),
        Response::Status { warnings, .. } if warnings.iter().any(|warning| warning.contains("DoSvc"))
    ));
    fs::remove_dir_all(dir).unwrap();
}
