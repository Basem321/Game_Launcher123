use super::*;

impl GuardEngine {
    pub(super) fn on_game_started(&mut self, exe_hint: String, profile: String) -> Response {
        let procs = process::snapshot_processes().unwrap_or_default();
        let game_pid = process::find_game_pid(&exe_hint, &procs);
        if let Some(j) = &mut self.active_journal {
            if j.game.exe.eq_ignore_ascii_case(&exe_hint) {
                let message = format!("already active for {}", j.game.exe);
                // The launcher may report the game before ToolHelp can see it;
                // adopt the PID on the detector's later confirmation.
                let updated = (j.game.pid.is_none() && game_pid.is_some()).then(|| {
                    j.game.pid = game_pid;
                    j.clone()
                });
                if let Some(updated) = updated {
                    if let Err(e) = self.persist_journal(&updated) {
                        return Response::Error {
                            code: "JOURNAL_WRITE_FAILED".into(),
                            msg: format!("failed to persist game PID: {e}"),
                        };
                    }
                }
                return Response::Ack { message };
            }
            return Response::Error {
                code: "ALREADY_ACTIVE".into(),
                msg: format!("Guard active for {}", j.game.exe),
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

        if self.profiles_unreadable {
            return Response::Error {
                code: "PROFILES_UNREADABLE".into(),
                msg: "profiles.json is unreadable and no valid backup is available; Guard activation refused"
                    .into(),
            };
        }

        let runtime_ctx = self.build_runtime_ctx(Some((None, &exe_hint)), &procs);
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
            GameRef {
                pid: game_pid,
                exe: exe_hint.clone(),
            },
        );
        if let Err(e) = self.persist_journal(&journal) {
            return Response::Error {
                code: "JOURNAL_WRITE_FAILED".into(),
                msg: format!("failed to write journal before actuation: {e}"),
            };
        }

        let notes =
            match self.apply_plan_actions(&mut journal, plan, &exe_hint, &procs, &runtime_ctx) {
                Ok(notes) => notes,
                Err(response) => return response,
            };

        let applied = journal.changes.len();
        *self
            .active_game_exe
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(journal.game.exe.clone());
        self.active_journal = Some(journal);
        self.agent_last_seen = Some(Instant::now());
        self.session_started = Some(Instant::now());
        self.adaptive_session_started_unix_ms = crate::paths::unix_now_ms();
        self.start_adaptive_session();
        if let Some(telemetry) = &self.telemetry {
            telemetry.set_session_active(true);
        }
        log_msg(
            &self.paths.log_file,
            &format!(
                "GUARD ON: profile={profile} exe_hint={exe_hint} changes={applied} notes={}",
                notes.len()
            ),
        );
        Response::Ack {
            message: format!("Guard active ({applied} changes, {} notes)", notes.len()),
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod apply_failure_tests;
