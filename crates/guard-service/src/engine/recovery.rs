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
        Catalog, GameRef, GuardProfiles, Journal, JournalChange, ServiceStartKind,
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
        };
        let engine = GuardEngine {
            paths,
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles: GuardProfiles::default(),
            profile_load_warnings: Vec::new(),
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            telemetry: None,
            agent_last_seen: None,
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
        journal.changes.push(JournalChange::Service {
            name: format!("RadialGuard_TestMissing_{}", std::process::id()),
            original_start: ServiceStartKind::Auto,
            was_running: true,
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
    fn force_clear_logs_full_journal_and_requires_no_active_session() {
        let (mut engine, dir) = test_engine();
        let journal = un_restorable_journal();
        let contents = serde_json::to_string(&journal).unwrap();
        fs::write(&engine.paths.journal_file, &contents).unwrap();

        assert!(matches!(force_clear(&mut engine), Response::Ack { .. }));
        assert!(!engine.paths.journal_file.exists());
        let log = fs::read_to_string(&engine.paths.log_file).unwrap();
        assert!(log.contains("FORCE CLEAR ignored journal BEGIN"));
        assert!(log.contains(&contents));
        assert!(log.contains("FORCE CLEAR ignored journal END"));

        engine.active_journal = Some(journal);
        fs::write(&engine.paths.journal_file, "must remain").unwrap();
        assert!(
            matches!(force_clear(&mut engine), Response::Error { code, .. } if code == "SESSION_ACTIVE")
        );
        assert!(engine.paths.journal_file.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
