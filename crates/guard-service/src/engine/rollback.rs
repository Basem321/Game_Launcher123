use super::*;

impl GuardEngine {
    /// Executes LIFO rollback of `active_journal` and removes `journal.json` on completion.
    pub fn rollback_active(&mut self) -> Vec<String> {
        let Some(mut journal) = self.active_journal.take() else {
            if let Some(telemetry) = &self.telemetry {
                telemetry.set_session_active(false);
            }
            return Vec::new();
        };
        self.agent_last_seen = None;
        if let Some(telemetry) = &self.telemetry {
            telemetry.set_session_active(false);
        }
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

    /// Rolls back after a stale agent heartbeat only when a process snapshot shows no game.
    pub fn rollback_after_agent_disconnect(&mut self) -> Vec<String> {
        let Some(last_seen) = self.agent_last_seen else { return Vec::new() };
        let elapsed_ms = last_seen.elapsed().as_millis().min(u64::MAX as u128) as u64;
        if self.active_journal.is_none() || !rollback_triggers::agent_timeout_elapsed(elapsed_ms) {
            return Vec::new();
        }
        let Some(game_exe) = self.active_journal.as_ref().map(|j| j.game.exe.clone()) else {
            return Vec::new();
        };
        let processes = match process::snapshot_processes() {
            Ok(processes) => processes,
            Err(error) => return vec![format!("agent-timeout rollback deferred: {error}")],
        };
        let game_running = processes
            .iter()
            .any(|entry| entry.exe.eq_ignore_ascii_case(&game_exe));
        if !rollback_triggers::should_rollback(
            rollback_triggers::RollbackTrigger::AgentDisconnected,
            elapsed_ms,
            true,
            false,
            game_running,
        ) {
            return Vec::new();
        }
        *self.active_game_exe.lock().unwrap() = None;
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

