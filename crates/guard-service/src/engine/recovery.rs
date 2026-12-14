//! Explicit journal retry and audited force-clear commands.

use super::GuardEngine;
use crate::paths::utc_now_iso;
use radial_ipc::Response;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};

pub(super) fn recover(engine: &mut GuardEngine) -> Response {
    if engine.active_journal.is_some() {
        return engine.on_game_stopped();
    }
    if !engine.paths.journal_file.exists() {
        return Response::Ack {
            message: "no rollback is pending".into(),
        };
    }

    engine.recover_open_journal();
    if engine.paths.journal_file.exists() {
        Response::Error {
            code: "ROLLBACK_PENDING".into(),
            msg: "rollback retry did not complete; journal retained".into(),
        }
    } else {
        Response::Ack {
            message: "journal rollback completed".into(),
        }
    }
}

pub(super) fn force_clear(engine: &mut GuardEngine) -> Response {
    if engine.active_journal.is_some() {
        return Response::Error {
            code: "SESSION_ACTIVE".into(),
            msg: "stop the active Guard session before force-clearing a journal".into(),
        };
    }
    if !engine.paths.journal_file.exists() {
        return Response::Ack {
            message: "no journal to clear".into(),
        };
    }
    // Give a valid journal one last normal restoration attempt before an
    // administrator chooses to discard any changes that still cannot restore.
    engine.recover_open_journal();
    if !engine.paths.journal_file.exists() {
        return Response::Ack {
            message: "final rollback completed; journal removed".into(),
        };
    }
    if let Err(e) = append_ignored_journal(&engine.paths.log_file, &engine.paths.journal_file) {
        return Response::Error {
            code: "FORCE_CLEAR_LOG_FAILED".into(),
            msg: format!("journal retained because its contents could not be logged: {e}"),
        };
    }
    match fs::remove_file(&engine.paths.journal_file) {
        Ok(()) => Response::Ack {
            message: "journal force-cleared; ignored contents were recorded in guard-service.log"
                .into(),
        },
        Err(e) => Response::Error {
            code: "FORCE_CLEAR_FAILED".into(),
            msg: format!("ignored journal was logged, but journal removal failed: {e}"),
        },
    }
}

fn append_ignored_journal(
    log_path: &std::path::Path,
    journal_path: &std::path::Path,
) -> io::Result<()> {
    let mut source = File::open(journal_path)?;
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    writeln!(log, "[{}] FORCE CLEAR ignored journal BEGIN", utc_now_iso())?;
    io::copy(&mut source, &mut log)?;
    writeln!(log, "\n[{}] FORCE CLEAR ignored journal END", utc_now_iso())?;
    log.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ServiceConfig;
    use crate::paths::GuardPaths;
    use radial_core::guard::{
        Catalog, GameRef, GuardProfiles, Journal, JournalChange, JournalState,
    };
    use std::sync::{Arc, Mutex};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn test_engine() -> (GuardEngine, std::path::PathBuf) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../artifacts/test-data/rust-unit")
            .join(format!("radial-guard-recover-{nonce}"));
        fs::create_dir_all(&dir).unwrap();
        let paths = GuardPaths {
            data_dir: dir.clone(),
            config_file: dir.join("config.json"),
            catalog_file: dir.join("catalog.json"),
            profiles_file: dir.join("profiles.json"),
            journal_file: dir.join("journal.json"),
            log_file: dir.join("guard-service.log"),
            tuning_gate_file: dir.join("tuning_gate.json"),
            adaptive_memory_file: dir.join("adaptive_memory.json"),
            adaptive_baseline_file: dir.join("adaptive_baseline.json"),
        };
        let engine = GuardEngine {
            paths,
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles: GuardProfiles::default(),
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
        (engine, dir)
    }

    fn un_restorable_journal() -> Journal {
        let mut journal = Journal::new(
            "synthetic-recovery-test".into(),
            "2026-11-27T00:00:00Z".into(),
            "balanced".into(),
            GameRef {
                pid: Some(0),
                exe: "synthetic-test.exe".into(),
            },
        );
        // An overlong value name is rejected by the registry API regardless of
        // elevation, so this restore always fails and must stay retryable.
        journal.changes.push(JournalChange::Registry {
            key: r"SOFTWARE\Microsoft\Windows NT\CurrentVersion".into(),
            value: "x".repeat(20_000),
            original: Some(0),
            key_created: false,
        });
        journal
    }

    #[test]
    fn failed_recover_retains_journal_reports_pending_and_rejects_new_session() {
        let (mut engine, dir) = test_engine();
        let journal = un_restorable_journal();
        fs::write(
            &engine.paths.journal_file,
            serde_json::to_vec(&journal).unwrap(),
        )
        .unwrap();

        assert!(
            matches!(recover(&mut engine), Response::Error { code, .. } if code == "ROLLBACK_PENDING")
        );
        assert!(engine.paths.journal_file.exists());
        assert!(matches!(
            engine.handle(radial_ipc::Request::Status),
            Response::Status {
                rollback_pending: true,
                active: false,
                ..
            }
        ));
        assert!(matches!(
            engine.handle(radial_ipc::Request::GameStarted {
                exe_hint: "synthetic-test.exe".into(),
                profile: "balanced".into(),
            }),
            Response::Error { code, .. } if code == "ROLLBACK_PENDING"
        ));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn journal_persistence_keeps_the_previous_snapshot_as_backup() {
        let (engine, dir) = test_engine();
        let mut journal = un_restorable_journal();
        engine.persist_journal(&journal).unwrap();
        let first = fs::read(&engine.paths.journal_file).unwrap();
        assert_eq!(
            fs::read(engine.paths.journal_file.with_extension("json.bak")).unwrap(),
            first
        );

        journal.state = JournalState::RolledBack;
        engine.persist_journal(&journal).unwrap();
        let current = fs::read(&engine.paths.journal_file).unwrap();
        assert_ne!(current, first);
        assert_eq!(
            fs::read(engine.paths.journal_file.with_extension("json.bak")).unwrap(),
            first
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn force_clear_logs_full_journal_and_requires_no_active_session() {
        let (mut engine, dir) = test_engine();
        let journal = un_restorable_journal();
        let contents = serde_json::to_string(&journal).unwrap();
        fs::write(&engine.paths.journal_file, &contents).unwrap();

        assert!(matches!(force_clear(&mut engine), Response::Ack { .. }));
        assert!(!engine.paths.journal_file.exists());
        let log = fs::read_to_string(&engine.paths.log_file).unwrap();
        assert!(log.contains("FORCE CLEAR ignored journal BEGIN"));
        assert!(log.contains("synthetic-recovery-test"));
        assert!(log.contains("FORCE CLEAR ignored journal END"));
        assert!(log.contains("STARTUP RECOVERY"));

        engine.active_journal = Some(journal);
        fs::write(&engine.paths.journal_file, "must remain").unwrap();
        assert!(
            matches!(force_clear(&mut engine), Response::Error { code, .. } if code == "SESSION_ACTIVE")
        );
        assert!(engine.paths.journal_file.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn force_clear_keeps_a_journal_when_final_rollback_is_successful() {
        let (mut engine, dir) = test_engine();
        let journal = Journal::new(
            "empty-recovery-test".into(),
            "2026-11-27T00:00:00Z".into(),
            "balanced".into(),
            GameRef {
                pid: None,
                exe: "synthetic-test.exe".into(),
            },
        );
        fs::write(
            &engine.paths.journal_file,
            serde_json::to_vec(&journal).unwrap(),
        )
        .unwrap();

        assert!(
            matches!(force_clear(&mut engine), Response::Ack { message } if message.contains("final rollback completed"))
        );
        assert!(!engine.paths.journal_file.exists());
        assert!(fs::read_to_string(&engine.paths.log_file)
            .unwrap()
            .contains("GUARD OFF"));
        fs::remove_dir_all(dir).unwrap();
    }
}
