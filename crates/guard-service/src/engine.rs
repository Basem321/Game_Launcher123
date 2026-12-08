//! Core Guard orchestration engine: startup journal recovery, policy planning, and LIFO rollback.

mod adaptive_actuate;
mod adaptive_engine;
mod apply_guard;
mod formatting;
mod recovery;
mod rollback;
mod rollback_triggers;
mod session;
mod status;
pub(crate) use status::status_response_from_disk;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fail_closed;
#[cfg(test)]
#[path = "engine/tests_status.rs"]
mod tests_status;

use crate::actuators::{power, process, qos, registry, services};
use crate::adaptive::AdaptiveController;
use crate::config::{
    load_catalog_with_warnings, load_config_with_warnings, load_profiles_with_warnings,
    save_profiles, ServiceConfig,
};
use crate::paths::{log_msg, new_session_id, utc_now_iso, write_atomic_fsync, GuardPaths};
use crate::telemetry::TelemetryControl;
use radial_core::guard::{
    Catalog, CatalogEntryKind, GameRef, GuardProfiles, Journal, JournalChange, JournalState,
    PlannedAction, PolicyEngine, ProtectedContext, ProtectedList, RuntimeContext, ThrottleSpec,
};
use radial_ipc::{Request, Response};
use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Stateful service coordinator protected by a Mutex inside the SCM/IPC server loop.
pub struct GuardEngine {
    pub paths: GuardPaths,
    pub cfg: ServiceConfig,
    pub catalog: Catalog,
    pub profiles: GuardProfiles,
    pub(crate) profiles_unreadable: bool,
    profile_load_warnings: Vec<String>,
    active_journal: Option<Journal>,
    session_counter: u64,
    active_game_exe: Arc<Mutex<Option<String>>>,
    manual_off_requested: Arc<AtomicBool>,
    telemetry: Option<TelemetryControl>,
    agent_last_seen: Option<Instant>,
    session_started: Option<Instant>,
    adaptive: Option<AdaptiveController>,
    adaptive_warnings: Vec<String>,
    adaptive_session_started_unix_ms: u64,
}

impl GuardEngine {
    /// Initializes engine paths/configs and immediately rolls back any open crash journal.
    pub fn init_and_recover() -> Self {
        let paths = GuardPaths::from_program_data();
        let _ = paths.ensure_dir();
        let (cfg, mut load_warnings) = load_config_with_warnings(&paths);
        let (catalog, catalog_warnings) = load_catalog_with_warnings(&paths);
        load_warnings.extend(catalog_warnings);
        let (profiles, profile_warnings, profiles_unreadable) = load_profiles_with_warnings(&paths);
        load_warnings.extend(profile_warnings);

        let mut engine = Self {
            paths,
            cfg,
            catalog,
            profiles,
            profiles_unreadable,
            profile_load_warnings: load_warnings,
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
        };
        engine.recover_open_journal();
        engine
    }

    pub fn active_game_exe_shared(&self) -> Arc<Mutex<Option<String>>> {
        Arc::clone(&self.active_game_exe)
    }

    pub(crate) fn manual_off_signal(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.manual_off_requested)
    }

    pub fn set_telemetry(&mut self, telem: TelemetryControl) {
        self.telemetry = Some(telem);
    }

    /// Checks `%ProgramData%\RadialGuard\journal.json` at startup and rolls back orphaned changes.
    pub fn recover_open_journal(&mut self) {
        let Ok(raw) = fs::read_to_string(&self.paths.journal_file) else {
            return;
        };
        let Ok(journal) = serde_json::from_str::<Journal>(&raw) else {
            let backup = self.paths.journal_file.with_extension("json.bak");
            let message = if !backup.exists() {
                match fs::copy(&self.paths.journal_file, &backup) {
                    Ok(_) => format!(
                        "CORRUPT journal.json found on startup; leaving intact and preserving {}",
                        backup.display()
                    ),
                    Err(e) => format!(
                        "CORRUPT journal.json found on startup; leaving intact (backup failed: {e})"
                    ),
                }
            } else {
                "CORRUPT journal.json found on startup; leaving intact (backup already exists)"
                    .to_string()
            };
            log_msg(&self.paths.log_file, &message);
            return;
        };
        if journal.state == JournalState::RolledBack {
            match fs::remove_file(&self.paths.journal_file) {
                Ok(()) => log_msg(
                    &self.paths.log_file,
                    &format!(
                        "STARTUP RECOVERY: removed completed journal {}",
                        journal.session_id
                    ),
                ),
                Err(e) => log_msg(
                    &self.paths.log_file,
                    &format!(
                        "STARTUP RECOVERY: completed journal {} could not be removed: {e}",
                        journal.session_id
                    ),
                ),
            }
            return;
        }
        if rollback_triggers::should_rollback(
            rollback_triggers::RollbackTrigger::StartupRecovery,
            0,
            false,
            journal.state == JournalState::Open,
            false,
        ) {
            log_msg(
                &self.paths.log_file,
                &format!(
                    "STARTUP RECOVERY: rolling back open journal {}",
                    journal.session_id
                ),
            );
            self.active_journal = Some(journal);
            let errs = self.rollback_active();
            *self.active_game_exe.lock().unwrap() = None;
            if !errs.is_empty() {
                log_msg(
                    &self.paths.log_file,
                    &format!("Recovery warnings: {}", errs.join("; ")),
                );
            }
        }
    }

    /// Dispatches one validated IPC `Request` and returns a `Response`.
    pub fn handle(&mut self, req: Request) -> Response {
        match req {
            Request::GameStarted { exe_hint, profile } => self.on_game_started(exe_hint, profile),
            Request::Off => self.on_game_stopped(),
            Request::Status => self.status_response(),
            Request::DryRun { profile } => self.dry_run(&profile),
            Request::AddUserProtected { exe } => self.add_user_protected(exe),
            Request::AddUserThrottle { exe, kbps } => self.add_user_throttle(exe, kbps),
            Request::ProtectApp { exe } => self.protect_app(exe),
            Request::RestoreOffender { id } => self.restore_offender(&id),
            Request::Recover => recovery::recover(self),
            Request::RecoverForceClear => recovery::force_clear(self),
            Request::GetMetrics => self.metrics_response(),
            Request::SessionContext { .. } => Response::Error {
                code: "BAD_REQUEST".into(),
                msg: "SessionContext is handled by the pipe layer".into(),
            },
            Request::AgentHeartbeat => {
                self.agent_last_seen = Some(Instant::now());
                Response::Ack {
                    message: "agent heartbeat recorded".into(),
                }
            }
        }
    }

    fn metrics_response(&self) -> Response {
        let Some(telem) = &self.telemetry else {
            return Response::Metrics {
                per_process_bps: Vec::new(),
                ping_ms: None,
                diagnosis: Some("Telemetry not initialized".into()),
                suggestion: None,
            };
        };
        telem.request_metrics();
        let snap = telem.snapshot.lock().unwrap();
        Response::Metrics {
            per_process_bps: snap.per_process_bps.clone(),
            ping_ms: snap.ping_ms,
            diagnosis: snap.diagnosis.clone(),
            suggestion: snap.suggestion.clone(),
        }
    }

    fn push_and_sync(&self, journal: &mut Journal, change: JournalChange) -> std::io::Result<()> {
        journal.changes.push(change);
        if let Err(error) = self.persist_journal(journal) {
            journal.changes.pop();
            return Err(error);
        }
        Ok(())
    }

    fn persist_journal(&self, journal: &Journal) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(journal)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let backup = self.paths.journal_file.with_extension("json.bak");
        let previous = if self.paths.journal_file.exists() {
            let bytes = fs::read(&self.paths.journal_file)?;
            write_atomic_fsync(&backup, &bytes)?;
            true
        } else {
            false
        };
        write_atomic_fsync(&self.paths.journal_file, &bytes)?;
        if !previous {
            write_atomic_fsync(&backup, &bytes)?;
        }
        Ok(())
    }

    pub(crate) fn profile_warnings(&self) -> Vec<String> {
        let mut warnings = self.profile_load_warnings.clone();
        warnings.extend(self.profiles.validate_catalog(&self.catalog));
        warnings
    }
}
