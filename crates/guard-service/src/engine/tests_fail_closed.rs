use super::*;
use std::time::{Duration, Instant};

#[test]
fn corrupt_profiles_rejects_game_started_without_mutating_system() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!("guard-profiles-unreadable-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("profiles.json"), b"{corrupt").unwrap();
    let paths = GuardPaths::from_data_dir(dir.clone());
    let (profiles, profile_load_warnings, profiles_unreadable) =
        crate::config::load_profiles_with_warnings(&paths);
    assert!(profiles_unreadable);

    let mut engine = GuardEngine {
        paths,
        cfg: ServiceConfig::default(),
        catalog: Catalog::default_builtin(),
        profiles,
        profiles_unreadable,
        profile_load_warnings,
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

    let resp = engine.handle(Request::GameStarted {
        exe_hint: "game.exe".into(),
        profile: "balanced".into(),
    });
    assert!(matches!(resp, Response::Error { code, .. } if code == "PROFILES_UNREADABLE"));
    assert!(engine.active_journal.is_none());
    assert!(!engine.paths.journal_file.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn watchdog_session_ttl_rolls_back_even_while_the_game_is_running() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!("guard-ttl-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let now = Instant::now();
    let mut engine = GuardEngine {
        paths: GuardPaths::from_data_dir(dir.clone()),
        cfg: ServiceConfig::default(),
        catalog: Catalog::default_builtin(),
        profiles: GuardProfiles::default(),
        profiles_unreadable: false,
        profile_load_warnings: Vec::new(),
        active_journal: Some(Journal::new(
            "sess-ttl".into(),
            "2026-11-27T00:00:00Z".into(),
            "balanced".into(),
            GameRef {
                pid: Some(std::process::id()),
                exe: "current.exe".into(),
            },
        )),
        session_counter: 1,
        active_game_exe: Arc::new(Mutex::new(Some("current.exe".into()))),
        manual_off_requested: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        telemetry: None,
        agent_last_seen: Some(now),
        session_started: Some(now),
        adaptive: None,
        adaptive_warnings: Vec::new(),
        adaptive_session_started_unix_ms: 0,
        rollback_retry_not_before: None,
    };

    let errors =
        engine.rollback_after_agent_disconnect_at(now + Duration::from_secs(12 * 60 * 60 + 1));

    assert!(errors.is_empty());
    assert!(engine.active_journal.is_none());
    assert!(engine.session_started.is_none());
    fs::remove_dir_all(dir).unwrap();
}
