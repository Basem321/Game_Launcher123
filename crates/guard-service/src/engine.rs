//! Core Guard orchestration engine: startup journal recovery, policy planning, and LIFO rollback.

mod recovery;

use crate::actuators::{process, qos, registry, services};
use crate::config::{load_catalog, load_config, load_profiles, save_profiles, ServiceConfig};
use crate::paths::{log_msg, new_session_id, utc_now_iso, write_atomic_fsync, GuardPaths};
use crate::telemetry::TelemetrySnapshot;
use radial_core::guard::{
    Catalog, CatalogEntryKind, GameRef, GuardProfiles, Journal, JournalChange, JournalState,
    PlannedAction, PolicyEngine, ProtectedContext, ProtectedList, RuntimeContext, ThrottleSpec,
};
use radial_ipc::{Request, Response};
use std::fs;
use std::sync::{Arc, Mutex};

/// Stateful service coordinator protected by a Mutex inside the SCM/IPC server loop.
pub struct GuardEngine {
    pub paths: GuardPaths,
    pub cfg: ServiceConfig,
    pub catalog: Catalog,
    pub profiles: GuardProfiles,
    active_journal: Option<Journal>,
    session_counter: u64,
    active_game_exe: Arc<Mutex<Option<String>>>,
    telemetry: Option<Arc<Mutex<TelemetrySnapshot>>>,
}

impl GuardEngine {
    /// Initializes engine paths/configs and immediately rolls back any open crash journal.
    pub fn init_and_recover() -> Self {
        let paths = GuardPaths::from_program_data();
        let _ = paths.ensure_dir();
        let cfg = load_config(&paths);
        let catalog = load_catalog(&paths);
        let profiles = load_profiles(&paths);

        let mut engine = Self {
            paths,
            cfg,
            catalog,
            profiles,
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            telemetry: None,
        };
        engine.recover_open_journal();
        engine
    }

    pub fn active_game_exe_shared(&self) -> Arc<Mutex<Option<String>>> {
        Arc::clone(&self.active_game_exe)
    }

    pub fn set_telemetry(&mut self, telem: Arc<Mutex<TelemetrySnapshot>>) {
        self.telemetry = Some(telem);
    }

    /// Checks `%ProgramData%\RadialGuard\journal.json` at startup and rolls back orphaned changes.
    pub fn recover_open_journal(&mut self) {
        let Ok(raw) = fs::read_to_string(&self.paths.journal_file) else {
            return;
        };
        let Ok(journal) = serde_json::from_str::<Journal>(&raw) else {
            log_msg(&self.paths.log_file, "CORRUPT journal.json found on startup; leaving intact");
            return;
        };
        if journal.state == JournalState::Open {
            log_msg(
                &self.paths.log_file,
                &format!("STARTUP RECOVERY: rolling back open journal {}", journal.session_id),
            );
            self.active_journal = Some(journal);
            let errs = self.rollback_active();
        *self.active_game_exe.lock().unwrap() = None;
            if !errs.is_empty() {
                log_msg(&self.paths.log_file, &format!("Recovery warnings: {}", errs.join("; ")));
            }
        }
    }

    /// Dispatches one validated IPC `Request` and returns a `Response`.
    pub fn handle(&mut self, req: Request) -> Response {
        match req {
            Request::GameStarted { pid, exe, profile } => self.on_game_started(pid, exe, profile),
            Request::GameStopped { pid } => self.on_game_stopped(Some(pid)),
            Request::Off => self.on_game_stopped(None),
            Request::Status => self.status_response(),
            Request::DryRun { profile } => self.dry_run(&profile),
            Request::AddUserProtected { exe } => self.add_user_protected(exe),
            Request::AddUserThrottle { exe, kbps } => self.add_user_throttle(exe, kbps),
            Request::Recover => recovery::recover(self),
            Request::RecoverForceClear => recovery::force_clear(self),
            Request::GetMetrics => self.metrics_response(),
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
        let snap = telem.lock().unwrap();
        Response::Metrics {
            per_process_bps: snap.per_process_bps.clone(),
            ping_ms: snap.ping_ms,
            diagnosis: snap.diagnosis.clone(),
            suggestion: snap.suggestion.clone(),
        }
    }

    fn on_game_started(&mut self, pid: u32, exe: String, profile: String) -> Response {
        if let Some(j) = &self.active_journal {
            if j.game.pid == pid {
                return Response::Ack {
                    message: format!("already active for PID {pid}"),
                };
            }
            return Response::Error {
                code: "ALREADY_ACTIVE".into(),
                msg: format!("Guard active for PID {} ({})", j.game.pid, j.game.exe),
            };
        }

        if self.paths.journal_file.exists() {
            self.recover_open_journal();
            if self.active_journal.is_some() || self.paths.journal_file.exists() {
                return Response::Error {
                    code: "ROLLBACK_PENDING".into(),
                    msg: "previous Guard changes are still awaiting rollback".into(),
                };
            }
        }

        let procs = process::snapshot_processes().unwrap_or_default();
        let runtime_ctx = self.build_runtime_ctx(Some((pid, &exe)), &procs);
        let plan = match PolicyEngine::plan(&self.catalog, &self.profiles, &profile, &runtime_ctx) {
            Ok(p) => p,
            Err(e) => {
                return Response::Error {
                    code: "INVALID_PROFILE".into(),
                    msg: e.to_string(),
                };
            }
        };

        self.session_counter += 1;
        let mut journal = Journal::new(
            new_session_id(self.session_counter),
            utc_now_iso(),
            profile.clone(),
            GameRef { pid, exe: exe.clone() },
        );
        if let Err(e) = self.persist_journal(&journal) {
            return Response::Error {
                code: "JOURNAL_WRITE_FAILED".into(),
                msg: format!("failed to write journal before actuation: {e}"),
            };
        }

        let mut notes = plan.warnings;
        for action in plan.actions {
            match action {
                PlannedAction::DisableService { name } => {
                    match services::inspect_service(&name) {
                        Ok(snap) => {
                            let pre = JournalChange::Service {
                                name: name.clone(),
                                original_start: snap.original_start,
                                was_running: snap.was_running,
                            };
                            if self.push_and_sync(&mut journal, pre).is_ok() {
                                if let Err(e) = services::disable_and_stop(&name, &snap) {
                                    journal.changes.pop();
                                    let _ = self.persist_journal(&journal);
                                    notes.push(format!("service {name} skipped: {e}"));
                                }
                            }
                        }
                        Err(e) => notes.push(format!("service {name} inspect failed: {e}")),
                    }
                }
                PlannedAction::SetRegistryDword { key, value, desired } => {
                    match registry::read_hklm_dword(&key, &value) {
                        Ok(orig) => {
                            let pre = JournalChange::Registry {
                                key: key.clone(),
                                value: value.clone(),
                                original: orig,
                            };
                            if self.push_and_sync(&mut journal, pre).is_ok() {
                                if let Err(e) = registry::set_or_restore_hklm_dword(&key, &value, Some(desired)) {
                                    journal.changes.pop();
                                    let _ = self.persist_journal(&journal);
                                    notes.push(format!("registry {value} failed: {e}"));
                                }
                            }
                        }
                        Err(e) => notes.push(format!("registry {value} read failed: {e}")),
                    }
                }
                PlannedAction::SuspendApp { exe: target } => {
                    for (cand_pid, start_time) in
                        process::find_suspend_candidates(&target, &procs, &runtime_ctx.protected)
                    {
                        let pre = JournalChange::ProcessSuspended {
                            pid: cand_pid,
                            exe: target.clone(),
                            start_time,
                        };
                        if self.push_and_sync(&mut journal, pre).is_ok() {
                            if let Err(e) = process::suspend_pid(cand_pid, &target, start_time) {
                                journal.changes.pop();
                                let _ = self.persist_journal(&journal);
                                notes.push(format!("suspend {target}({cand_pid}) failed: {e}"));
                            }
                        }
                    }
                }
                PlannedAction::ThrottleApp { exe: target, policy_name, kbps } => {
                    let pre = JournalChange::QosPolicy {
                        name: policy_name.clone(),
                    };
                    if self.push_and_sync(&mut journal, pre).is_ok() {
                        if let Err(e) = qos::apply_throttle(&policy_name, &target, kbps) {
                            journal.changes.pop();
                            let _ = self.persist_journal(&journal);
                            notes.push(format!("qos {target} failed: {e}"));
                        }
                    }
                }
            }
        }

        let applied = journal.changes.len();
        *self.active_game_exe.lock().unwrap() = Some(journal.game.exe.clone());
        self.active_journal = Some(journal);
        log_msg(
            &self.paths.log_file,
            &format!("GUARD ON: profile={profile} pid={pid} changes={applied} notes={}", notes.len()),
        );
        Response::Ack {
            message: format!("Guard active ({applied} changes, {} notes)", notes.len()),
        }
    }

    fn on_game_stopped(&mut self, pid: Option<u32>) -> Response {
        if let (Some(want_pid), Some(j)) = (pid, &self.active_journal) {
            if want_pid != 0 && j.game.pid != want_pid {
                return Response::Ack {
                    message: format!("ignored GameStopped({want_pid}); active PID is {}", j.game.pid),
                };
            }
        }
        if self.active_journal.is_none() {
            self.recover_open_journal();
            return Response::Ack {
                message: "Guard already inactive".into(),
            };
        }
        let errs = self.rollback_active();
        *self.active_game_exe.lock().unwrap() = None;
        if errs.is_empty() {
            Response::Ack {
                message: "Guard stopped and all changes rolled back".into(),
            }
        } else {
            Response::Error {
                code: "PARTIAL_ROLLBACK".into(),
                msg: errs.join("; "),
            }
        }
    }

    /// Executes LIFO rollback of `active_journal` and removes `journal.json` on completion.
    pub fn rollback_active(&mut self) -> Vec<String> {
        let Some(mut journal) = self.active_journal.take() else {
            return Vec::new();
        };
        let mut errs = journal.rollback_with(|ch| match ch {
            JournalChange::ProcessSuspended { pid, start_time, .. } => {
                process::resume_pid(*pid, *start_time)
            }
            JournalChange::QosPolicy { name } => qos::remove_throttle(name),
            JournalChange::Registry { key, value, original } => {
                registry::set_or_restore_hklm_dword(key, value, *original)
            }
            JournalChange::Service { name, original_start, was_running } => {
                services::restore_service(name, *original_start, *was_running)
            }
        });

        // Keep a retryable journal on disk before reporting the session inactive.
        // An empty open journal is also safe if cleanup itself fails: startup can retry deletion.
        journal.state = JournalState::Open;
        if let Err(e) = self.persist_journal(&journal) {
            errs.push(format!("failed to persist rollback progress: {e}"));
        }
        if errs.is_empty() {
            if let Err(e) = fs::remove_file(&self.paths.journal_file) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    errs.push(format!("failed to remove completed journal: {e}"));
                }
            }
        }
        log_msg(
            &self.paths.log_file,
            &format!("GUARD OFF: session={} rollback_errs={}", journal.session_id, errs.len()),
        );
        errs
    }

    fn status_response(&self) -> Response {
        match &self.active_journal {
            Some(j) => Response::Status {
                active: true,
                profile: Some(j.profile.clone()),
                game_pid: Some(j.game.pid),
                game_exe: Some(j.game.exe.clone()),
                changes: j.changes.iter().map(summarize_change).collect(),
                rollback_pending: false,
            },
            None => Response::Status {
                active: false,
                profile: None,
                game_pid: None,
                game_exe: None,
                changes: Vec::new(),
                rollback_pending: self.paths.journal_file.exists(),
            },
        }
    }

    fn dry_run(&self, profile: &str) -> Response {
        let procs = process::snapshot_processes().unwrap_or_default();
        let runtime_ctx = self.build_runtime_ctx(None, &procs);
        match PolicyEngine::plan(&self.catalog, &self.profiles, profile, &runtime_ctx) {
            Ok(plan) => Response::DryRunReport {
                would_touch: plan.actions.iter().map(summarize_action).collect(),
                skipped: plan
                    .skipped
                    .into_iter()
                    .map(|s| format!("{}: {}", s.target, s.reason))
                    .collect(),
                warnings: plan.warnings,
            },
            Err(e) => Response::Error {
                code: "INVALID_PROFILE".into(),
                msg: e.to_string(),
            },
        }
    }

    fn add_user_protected(&mut self, exe: String) -> Response {
        if !self.profiles.user_protected.iter().any(|x| x.eq_ignore_ascii_case(&exe)) {
            self.profiles.user_protected.push(exe.clone());
            if let Err(e) = save_profiles(&self.paths, &self.profiles) {
                return Response::Error {
                    code: "SAVE_FAILED".into(),
                    msg: format!("failed to persist profiles: {e}"),
                };
            }
        }
        Response::Ack {
            message: format!("added '{exe}' to user protected list"),
        }
    }

    fn add_user_throttle(&mut self, exe: String, kbps: u32) -> Response {
        let pctx = ProtectedContext {
            user_protected: self.profiles.user_protected.clone(),
            ..Default::default()
        };
        if ProtectedList::is_protected_exe(&exe, None, None, &pctx) {
            return Response::Error {
                code: "PROTECTED_TARGET".into(),
                msg: format!("'{exe}' is on the Deny List or UserProtected list"),
            };
        }
        let kbps = kbps.max(16);
        if let Some(existing) = self
            .profiles
            .user_throttles
            .iter_mut()
            .find(|t| t.exe.eq_ignore_ascii_case(&exe))
        {
            existing.kbps = kbps;
        } else {
            self.profiles.user_throttles.push(ThrottleSpec {
                exe: exe.clone(),
                kbps,
            });
        }
        if let Err(e) = save_profiles(&self.paths, &self.profiles) {
            return Response::Error {
                code: "SAVE_FAILED".into(),
                msg: format!("failed to persist profiles: {e}"),
            };
        }
        Response::Ack {
            message: format!("added '{exe}' throttle ({kbps} kbps)"),
        }
    }

    fn build_runtime_ctx(&self, game: Option<(u32, &str)>, procs: &[process::ProcEntry]) -> RuntimeContext {
        let mut svc_names = Vec::new();
        for e in &self.catalog.entries {
            if e.kind == CatalogEntryKind::Service {
                svc_names.push(e.target.clone());
            }
        }
        let service_dependents = services::query_active_dependents(&svc_names);
        let (game_pid, game_exe, game_tree_pids) = match game {
            Some((pid, exe)) => (Some(pid), Some(exe.to_string()), process::collect_process_tree(pid, procs)),
            None => (None, None, Vec::new()),
        };
        RuntimeContext {
            protected: ProtectedContext {
                game_pid,
                game_exe,
                game_tree_pids,
                protected_folders: Vec::new(),
                user_protected: self.profiles.user_protected.clone(),
            },
            service_dependents,
        }
    }

    fn push_and_sync(&self, journal: &mut Journal, change: JournalChange) -> std::io::Result<()> {
        journal.changes.push(change);
        self.persist_journal(journal)
    }

    fn persist_journal(&self, journal: &Journal) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(journal)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        write_atomic_fsync(&self.paths.journal_file, &bytes)
    }
}

fn summarize_change(c: &JournalChange) -> String {
    match c {
        JournalChange::Service { name, original_start, was_running } => {
            format!("service:{name} (orig={original_start:?}, was_running={was_running})")
        }
        JournalChange::Registry { value, original, .. } => format!("reg:{value} (orig={original:?})"),
        JournalChange::ProcessSuspended { pid, exe, .. } => format!("suspend:{exe} (pid={pid})"),
        JournalChange::QosPolicy { name } => format!("qos:{name}"),
    }
}

fn summarize_action(a: &PlannedAction) -> String {
    match a {
        PlannedAction::DisableService { name } => format!("service:{name}"),
        PlannedAction::SetRegistryDword { value, desired, .. } => format!("reg:{value}={desired}"),
        PlannedAction::SuspendApp { exe } => format!("suspend:{exe}"),
        PlannedAction::ThrottleApp { exe, kbps, .. } => format!("throttle:{exe} ({kbps} kbps)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn new_session_is_rejected_while_unreadable_journal_remains() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let data_dir = std::env::temp_dir().join(format!("radial-guard-engine-{nonce}"));
        fs::create_dir_all(&data_dir).unwrap();
        let journal_file = data_dir.join("journal.json");
        fs::write(&journal_file, b"not valid json").unwrap();
        let paths = GuardPaths {
            data_dir: data_dir.clone(),
            config_file: data_dir.join("config.json"),
            catalog_file: data_dir.join("catalog.json"),
            profiles_file: data_dir.join("profiles.json"),
            journal_file: journal_file.clone(),
            log_file: data_dir.join("guard-service.log"),
        };
        let mut engine = GuardEngine {
            paths,
            cfg: ServiceConfig::default(),
            catalog: Catalog::default_builtin(),
            profiles: GuardProfiles::default(),
            active_journal: None,
            session_counter: 0,
            active_game_exe: Arc::new(Mutex::new(None)),
            telemetry: None,
        };

        let response = engine.on_game_started(100, "sample.exe".into(), "balanced".into());
        assert!(matches!(
            response,
            Response::Error { code, .. } if code == "ROLLBACK_PENDING"
        ));
        assert!(journal_file.exists());

        fs::remove_dir_all(data_dir).unwrap();
    }
}
