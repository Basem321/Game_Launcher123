use super::*;

/// Bounded interval between watchdog retries of a failed disk rollback.
const ROLLBACK_RETRY_INTERVAL_SECS: u64 = 30;

impl GuardEngine {
    /// Executes LIFO rollback of `active_journal` and removes `journal.json` on completion.
    pub fn rollback_active(&mut self) -> Vec<String> {
        self.finish_adaptive_session();
        let Some(mut journal) = self.active_journal.take() else {
            if let Some(telemetry) = &self.telemetry {
                telemetry.set_session_active(false);
            }
            return Vec::new();
        };
        self.agent_last_seen = None;
        self.session_started = None;
        if let Some(telemetry) = &self.telemetry {
            telemetry.set_session_active(false);
        }
        let mut errs = journal.rollback_with(|ch| self.restore_change(ch));

        // Persist retryable progress (Open with only failed changes) or a
        // completed RolledBack marker if removal below fails. Startup treats
        // RolledBack as cleanup-only instead of retrying rollback.
        if let Err(e) = self.persist_journal(&journal) {
            errs.push(format!("failed to persist rollback progress: {e}"));
        }
        if errs.is_empty() {
            if let Err(e) = fs::remove_file(&self.paths.journal_file) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    errs.push(format!("failed to remove completed journal: {e}"));
                }
            }
            if errs.is_empty() {
                // Confirmed recovery: the backup snapshot must not outlive
                // the journal it backed up (BUG-003).
                self.remove_journal_backup();
            }
        }
        // BUG-001: a failed rollback keeps its remaining changes on disk
        // (persisted above as Open). Schedule bounded watchdog retries so
        // transient actuator failures are not stranded until the next
        // manual Off/GameStarted/restart.
        self.rollback_retry_not_before = if errs.is_empty() {
            None
        } else {
            Some(Instant::now() + Duration::from_secs(ROLLBACK_RETRY_INTERVAL_SECS))
        };
        log_msg(
            &self.paths.log_file,
            &format!(
                "GUARD OFF: session={} rollback_errs={}",
                journal.session_id,
                errs.len()
            ),
        );
        errs
    }

    /// Restores a single journaled change. Shared by rollback and by the
    /// engine's failure path so a partially applied action is undone at once.
    pub(super) fn restore_change(&self, change: &JournalChange) -> Result<(), String> {
        match change {
            JournalChange::ProcessSuspended {
                pid, start_time, ..
            } => process::resume_pid(*pid, *start_time),
            JournalChange::QosPolicy { name, .. } => qos::remove_throttle(name),
            JournalChange::TuningRegistry {
                key,
                value,
                original,
                ..
            } => registry::set_or_restore_hklm_dword(key, value, *original, false),
            JournalChange::CoreParking { original, .. } => match original {
                Some(value) => power::write_core_parking_ac(*value).map(|_| ()),
                None => Ok(()),
            },
            JournalChange::Registry {
                key,
                value,
                original,
                key_created,
            } => registry::set_or_restore_hklm_dword(key, value, *original, *key_created),
            JournalChange::Service {
                name,
                original_start,
                was_running,
            } => services::restore_service(name, *original_start, *was_running),
        }
    }

    /// Watchdog tick: rolls back on an expired session TTL, or after a stale
    /// agent heartbeat when a PID+exe snapshot shows the game is gone.
    pub fn rollback_after_agent_disconnect(&mut self) -> Vec<String> {
        self.rollback_after_agent_disconnect_at(Instant::now())
    }

    pub(super) fn rollback_after_agent_disconnect_at(&mut self, now: Instant) -> Vec<String> {
        if self.active_journal.is_none() {
            // BUG-001: a previous rollback failed and left an Open journal
            // on disk. Retry it from disk on a bounded interval instead of
            // stranding the applied changes until some future request.
            if !self.paths.journal_file.exists() {
                return Vec::new();
            }
            let due = self
                .rollback_retry_not_before
                .is_none_or(|deadline| now >= deadline);
            if !due {
                return Vec::new();
            }
            self.rollback_retry_not_before =
                Some(now + Duration::from_secs(ROLLBACK_RETRY_INTERVAL_SECS));
            self.recover_open_journal();
            return if self.paths.journal_file.exists() {
                vec!["rollback retry did not complete; journal retained".into()]
            } else {
                Vec::new()
            };
        }
        let Some(journal) = &self.active_journal else {
            return Vec::new();
        };
        let game_pid = journal.game.pid;
        let game_exe = journal.game.exe.clone();

        if let Some(started) = self.session_started {
            let session_ms = now
                .duration_since(started)
                .as_millis()
                .min(u64::MAX as u128) as u64;
            if rollback_triggers::session_ttl_elapsed(session_ms) {
                log_msg(
                    &self.paths.log_file,
                    &format!("SESSION TTL reached ({session_ms} ms); forcing rollback"),
                );
                *self
                    .active_game_exe
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                return self.rollback_active();
            }
        }

        let Some(last_seen) = self.agent_last_seen else {
            return Vec::new();
        };
        let elapsed_ms = now
            .duration_since(last_seen)
            .as_millis()
            .min(u64::MAX as u128) as u64;
        if !rollback_triggers::agent_timeout_elapsed(elapsed_ms) {
            return Vec::new();
        }
        let processes = match process::snapshot_processes() {
            Ok(processes) => processes,
            Err(error) => return vec![format!("agent-timeout rollback deferred: {error}")],
        };
        let game_running = processes.iter().any(|entry| {
            rollback_triggers::game_process_matches(game_pid, &game_exe, entry.pid, &entry.exe)
        });
        if !rollback_triggers::should_rollback(
            rollback_triggers::RollbackTrigger::AgentDisconnected,
            elapsed_ms,
            true,
            false,
            game_running,
        ) {
            return Vec::new();
        }
        *self
            .active_game_exe
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        self.rollback_active()
    }

    pub fn rollback_for_service_stop(&mut self) -> Vec<String> {
        if !rollback_triggers::should_rollback(
            rollback_triggers::RollbackTrigger::ServiceStop,
            0,
            self.active_journal.is_some(),
            false,
            false,
        ) {
            return Vec::new();
        }
        self.rollback_active()
    }
}
