use super::*;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn test_dir(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../artifacts/test-data/rust-unit")
        .join(format!("radial-guard-{label}-{nonce}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn current_game_journal(pid: Option<u32>) -> Journal {
    let exe = std::env::current_exe()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    Journal::new(
        "watchdog-session".into(),
        "2026-12-05T00:00:00Z".into(),
        "balanced".into(),
        GameRef { pid, exe },
    )
}

fn bare_engine(dir: &std::path::Path) -> GuardEngine {
    GuardEngine {
        paths: GuardPaths {
            data_dir: dir.to_path_buf(),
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
        profiles: GuardProfiles::default(),
        profiles_unreadable: false,
        profile_load_warnings: Vec::new(),
        active_journal: None,
        session_counter: 0,
        active_game_exe: Arc::new(Mutex::new(None)),
        manual_off_requested: Arc::new(AtomicBool::new(false)),
        telemetry: None,
        agent_last_seen: None,
        session_started: None,
        adaptive: None,
        adaptive_warnings: Vec::new(),
        adaptive_session_started_unix_ms: 0,
        rollback_retry_not_before: None,
    }
}
#[test]
fn corrupt_main_recovers_from_valid_open_backup() {
    let dir = test_dir("corrupt-bak-recovers");
    let mut engine = bare_engine(&dir);
    engine.active_journal = None;
    let backup_journal = current_game_journal(None);
    fs::write(
        engine.paths.journal_file.with_extension("json.bak"),
        serde_json::to_vec(&backup_journal).unwrap(),
    )
    .unwrap();
    fs::write(&engine.paths.journal_file, b"{ truncated").unwrap();

    engine.recover_open_journal();

    assert!(
        !engine.paths.journal_file.exists(),
        "corrupt primary replaced and rolled back from backup"
    );
    assert!(
        !engine
            .paths
            .journal_file
            .with_extension("json.bak")
            .exists(),
        "backup removed after confirmed recovery"
    );
    let log = fs::read_to_string(&engine.paths.log_file).unwrap();
    assert!(
        log.contains("recovered") && log.contains("journal.json.bak"),
        "{log}"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn corrupt_main_and_backup_preserves_corrupt_bytes_without_valid_recovery() {
    let dir = test_dir("corrupt-both");
    let mut engine = bare_engine(&dir);
    engine.active_journal = None;
    fs::write(&engine.paths.journal_file, b"{ primary corrupt").unwrap();
    fs::write(
        engine.paths.journal_file.with_extension("json.bak"),
        b"{ backup also corrupt",
    )
    .unwrap();

    engine.recover_open_journal();

    assert!(
        engine.paths.journal_file.exists(),
        "primary retained for admin"
    );
    assert_eq!(
        fs::read(engine.paths.journal_file.with_extension("json.bak")).unwrap(),
        b"{ primary corrupt",
        "invalid backup replaced by archived corrupt primary bytes"
    );
    assert!(engine.active_journal.is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn watchdog_retries_failed_disk_rollback_after_interval() {
    let dir = test_dir("watchdog-retry");
    let now = Instant::now();
    let mut journal = current_game_journal(None);
    // Restore always fails: overlong registry value name is rejected by
    // the registry API regardless of elevation (same trick as recovery tests).
    journal.changes.push(JournalChange::Registry {
        key: r"SOFTWARE\Microsoft\Windows NT\CurrentVersion".into(),
        value: "x".repeat(20_000),
        original: Some(0),
        key_created: false,
    });
    let mut engine = bare_engine(&dir);
    engine.active_journal = None;
    engine.session_started = None;
    engine.agent_last_seen = None;
    fs::write(
        &engine.paths.journal_file,
        serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();

    // First watchdog tick: retry attempted, fails, journal retained.
    let errs = engine.rollback_after_agent_disconnect_at(now);
    assert!(!errs.is_empty());
    assert!(engine.paths.journal_file.exists());

    // Immediate second tick: backoff suppresses re-attempt storm.
    let errs = engine.rollback_after_agent_disconnect_at(now + Duration::from_secs(1));
    assert!(errs.is_empty(), "not due yet: {errs:?}");

    // Replace the un-restorable journal with a restorable empty one and
    // expire the backoff: the next due tick must complete the rollback.
    let clean = current_game_journal(None);
    fs::write(
        &engine.paths.journal_file,
        serde_json::to_vec(&clean).unwrap(),
    )
    .unwrap();
    engine.rollback_retry_not_before = Some(now);
    let errs = engine.rollback_after_agent_disconnect_at(now + Duration::from_secs(31));
    assert!(errs.is_empty(), "{errs:?}");
    assert!(!engine.paths.journal_file.exists());
    fs::remove_dir_all(dir).unwrap();
}
